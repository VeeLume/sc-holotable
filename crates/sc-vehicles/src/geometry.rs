//! A loadout in 3D: the hull mesh and its collision shell by damage part,
//! and where each mounted item sits, in the ship's frame (x right, y
//! forward, z up, metres).

use std::collections::{BTreeMap, HashMap};

use sc_extract::{
    AnimationClip, AnimationDatabase, AssetSource, ChrParams, Datacore, Fragment, Guid, Mesh,
    MeshGeometry, MeshNode, PhysicsProxies, RecordCollection,
};
use sc_items_visuals::Visuals;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::{Mounted, Vehicle, Vehicles};

/// A 3 × 4 row-major transform: rotation / scale in the first three
/// columns, translation in the fourth.
pub type Transform = [[f32; 4]; 3];

const IDENTITY: Transform = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// Every entity's root geometry path
/// (`SGeometryResourceParams.Geometry.Geometry.Geometry.path`), keyed by
/// `EntityClassDefinition` GUID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GeometryPaths {
    by_guid: HashMap<Guid, String>,
}

impl GeometryPaths {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn build(datacore: &Datacore) -> Self {
        let store = datacore.records();
        let by_guid = store
            .records
            .multi_feature
            .entity_class_definition
            .iter()
            .filter_map(|(&guid, h)| {
                let ecd = h.get(&store.pools)?;
                Some((guid, crate::vehicle::geometry(ecd, &store.pools)?))
            })
            .collect();
        Self { by_guid }
    }
}

impl RecordCollection for GeometryPaths {
    type Item = String;

    fn get(&self, guid: &Guid) -> Option<&String> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &String)> + '_ {
        self.by_guid.iter()
    }
}

/// The hull and the mounted items of one loadout in the ship frame.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HullGeometry {
    /// The hull's render mesh grouped by damage part: what to draw. It is
    /// not closed everywhere (the Constellation Mk V's belly under its
    /// power plants is open).
    pub parts: Vec<PartMesh>,
    /// The hull's ray-colliding physics proxies grouped by damage part: what
    /// shots hit. Closed shells, a little proud of the render skin (0.18 m
    /// on the Centaurus body).
    pub collision: Vec<PartMesh>,
    /// Each hull mesh node (by name, as the geometry file spells it) under
    /// a damage part, to that part's name: how a renderer drawing the hull
    /// file itself colours it by part.
    pub node_parts: BTreeMap<String, String>,
    /// Where each mounted item sits, outermost first (docked vehicles
    /// left out).
    pub placements: Vec<Placement>,
}

/// The triangles of one hull damage part (a vehicle-XML `Part` with
/// `damageMax`), ship frame: render mesh or collision shell.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PartMesh {
    /// The vehicle-XML part (and mesh node) name; empty for geometry under
    /// no damage part.
    pub part: String,
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// A mounted item in the ship frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    /// Port path from the hull (`turret/gimbal/gun`).
    pub path: String,
    pub item: Guid,
    /// The item's frame in the ship frame: the port helper it sits on.
    pub transform: Transform,
    /// The item mesh's bounds in its own frame; `None` without geometry.
    pub bounds: Option<Aabb>,
    /// For a seat, where a seated character attaches, in the ship frame:
    /// the node `SCItemSeatParams.actorAttachment.boneName` names
    /// ([`Seat::actor_bone`](sc_items_visuals::Seat::actor_bone)), in
    /// the seat's seated pose. Its +y is the way the character faces and
    /// the pilot's view looks with free look centred (the GAMA Hyun's,
    /// 0.96° nose-down, puts its mining titles 4–6 px from where the
    /// screen shows them, 21–27 px with a level view). `None` for other
    /// items or when the node is missing.
    pub sit: Option<Transform>,
}

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Aabb {
    fn grow(&mut self, p: [f32; 3]) {
        self.min = std::array::from_fn(|i| self.min[i].min(p[i]));
        self.max = std::array::from_fn(|i| self.max[i].max(p[i]));
    }

    /// The eight corners.
    pub fn corners(&self) -> [[f32; 3]; 8] {
        let (a, b) = (self.min, self.max);
        std::array::from_fn(|i| {
            [
                if i & 1 == 0 { a[0] } else { b[0] },
                if i & 2 == 0 { a[1] } else { b[1] },
                if i & 4 == 0 { a[2] } else { b[2] },
            ]
        })
    }
}

impl HullGeometry {
    /// Read `vehicle`'s hull geometry and place `loadout`'s items.
    ///
    /// Each hull node's triangles, render and physics proxy alike, go to
    /// the nearest node above it (itself included) named after a damage
    /// part: the engine names a damage part's mesh node after the
    /// vehicle-XML `Part` (`node=Part` in the node properties). The proxies
    /// kept are those ray queries test ([`sc_extract::ProxyKind::hits_rays`]).
    ///
    /// An item sits where its port puts it. An item's port names its helper
    /// node and an offset from it (`SItemPortDef.AttachmentImplementation`,
    /// read through `visuals`), and may name the attached item's own helper
    /// that meets it (`ItemOffsetHelperName`). A port that names no helper,
    /// every hull port among them, uses the node named after the port: the
    /// engine's attach rule, joined by name within one mesh. A seat whose
    /// Mannequin database has a `SeatState` `Retract` fragment is posed at
    /// that clip's end, the pose it holds with someone in it; other animated
    /// items stay in their bind pose.
    pub fn read(
        assets: &AssetSource,
        vehicle: &Vehicle,
        loadout: &[Mounted],
        vehicles: &Vehicles,
        visuals: &Visuals,
        paths: &GeometryPaths,
    ) -> Option<Self> {
        let path = vehicle.geometry.as_deref()?;
        let hull = match MeshGeometry::read(assets, path) {
            Ok(g) => g,
            Err(error) => {
                warn!(path, %error, "hull geometry unreadable");
                return None;
            }
        };
        let world = world_transforms(&hull.nodes);
        let damage_parts: std::collections::HashSet<String> = vehicle
            .hull
            .iter()
            .filter(|p| p.damage_max > 0.0)
            .map(|p| p.name.to_ascii_lowercase())
            .collect();
        // Each node's damage part: itself or its nearest such ancestor.
        let owner: Vec<Option<usize>> = (0..hull.nodes.len())
            .map(|mut i| {
                loop {
                    if damage_parts.contains(&hull.nodes[i].name.to_ascii_lowercase()) {
                        return Some(i);
                    }
                    i = hull.nodes[i].parent?;
                }
            })
            .collect();
        let mut parts: HashMap<Option<usize>, PartMesh> = HashMap::new();
        for s in &hull.submeshes {
            let Some(node) = s.node else {
                continue;
            };
            let key = owner[node];
            let mesh = parts.entry(key).or_insert_with(|| PartMesh {
                part: key.map(|k| hull.nodes[k].name.clone()).unwrap_or_default(),
                ..PartMesh::default()
            });
            let m = &world[node];
            let range = s.first_index as usize..(s.first_index + s.index_count) as usize;
            let mut remap: HashMap<u32, u32> = HashMap::new();
            for &i in &hull.indices[range] {
                let next = mesh.positions.len() as u32;
                let j = *remap.entry(i).or_insert_with(|| {
                    mesh.positions.push(apply(m, hull.positions[i as usize]));
                    next
                });
                mesh.indices.push(j);
            }
        }
        let mut parts: Vec<PartMesh> = parts.into_values().collect();
        parts.sort_by(|a, b| a.part.cmp(&b.part));

        let proxies = PhysicsProxies::read(assets, path).unwrap_or_else(|error| {
            warn!(path, %error, "hull physics proxies unreadable");
            PhysicsProxies::default()
        });
        let mut collision: HashMap<Option<usize>, PartMesh> = HashMap::new();
        for p in proxies.proxies.iter().filter(|p| p.kind.hits_rays()) {
            let key = p.node.and_then(|n| owner[n]);
            let mesh = collision.entry(key).or_insert_with(|| PartMesh {
                part: key.map(|k| hull.nodes[k].name.clone()).unwrap_or_default(),
                ..PartMesh::default()
            });
            let m = p.node.map_or(&IDENTITY, |n| &world[n]);
            let (positions, indices) = p.shape.triangles();
            let base = mesh.positions.len() as u32;
            mesh.positions
                .extend(positions.into_iter().map(|v| apply(m, v)));
            mesh.indices.extend(indices.into_iter().map(|i| base + i));
        }
        let mut collision: Vec<PartMesh> = collision.into_values().collect();
        collision.sort_by(|a, b| a.part.cmp(&b.part));
        if collision.is_empty() {
            warn!(
                path,
                "no physics proxies; shots fall back to the render mesh"
            );
            collision = parts.clone();
        }

        let node_parts = owner
            .iter()
            .enumerate()
            .filter_map(|(i, o)| Some((hull.nodes[i].name.clone(), hull.nodes[(*o)?].name.clone())))
            .collect();

        let mut placements = Vec::new();
        let mut meshes: HashMap<String, Option<ItemMesh>> = HashMap::new();
        let helpers = helper_map(&hull, &world);
        let ctx = PlaceContext {
            vehicles,
            visuals,
            paths,
            assets,
        };
        place(
            &ctx,
            loadout,
            None,
            "",
            &IDENTITY,
            &helpers,
            &mut meshes,
            &mut placements,
        );
        debug!(
            parts = parts.len(),
            collision = collision.len(),
            placements = placements.len(),
            "hull geometry"
        );
        Some(Self {
            parts,
            collision,
            node_parts,
            placements,
        })
    }
}

/// An item mesh's bounds and helper nodes, in its own frame.
#[derive(Clone)]
struct ItemMesh {
    bounds: Option<Aabb>,
    helpers: HashMap<String, Transform>,
}

#[allow(clippy::too_many_arguments)]
fn place(
    ctx: &PlaceContext,
    level: &[Mounted],
    holder: Option<&Guid>,
    prefix: &str,
    parent: &Transform,
    helpers: &HashMap<String, Transform>,
    meshes: &mut HashMap<String, Option<ItemMesh>>,
    out: &mut Vec<Placement>,
) {
    for m in level {
        let Some(item) = m.item else {
            continue;
        };
        if ctx.vehicles.get(&item).is_some() {
            continue;
        }
        let path = format!("{prefix}{}", m.port);
        let mesh = ctx.paths.get(&item).and_then(|p| {
            let pose = seated_pose(ctx, &item, p);
            let key = match &pose {
                Some((clip, frame)) => format!("{}@{}#{frame}", p.to_ascii_lowercase(), clip.name),
                None => p.to_ascii_lowercase(),
            };
            meshes
                .entry(key)
                .or_insert_with(|| read_item(ctx.assets, p, pose.as_ref()))
                .clone()
        });
        // The holder's port definition: the port is the holder's own, so
        // this is a lookup within one record, not a cross-record join.
        let port = holder.and_then(|h| ctx.visuals.get(h)).and_then(|v| {
            v.ports
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&m.port))
        });
        let helper_name = port
            .and_then(|p| p.helper.as_deref())
            .unwrap_or(&m.port)
            .to_ascii_lowercase();
        let local = helpers.get(&helper_name);
        if local.is_none() {
            debug!(port = %m.port, helper = %helper_name, "no helper node; placed at its holder");
        }
        let mut transform = mul(parent, local.unwrap_or(&IDENTITY));
        if let Some(p) = port {
            transform = mul(&transform, &offset(p.offset.position, p.offset.rotation));
            // The item's own helper meets the port's, not its origin.
            if let Some(h) = p.item_offset_helper.as_deref() {
                match mesh
                    .as_ref()
                    .and_then(|m| m.helpers.get(&h.to_ascii_lowercase()))
                {
                    Some(t) => transform = mul(&transform, &invert(t)),
                    None => debug!(port = %m.port, helper = h, "item offset helper not found"),
                }
            }
        }
        let bounds = mesh.as_ref().and_then(|m| m.bounds);
        // The seat's own node: a lookup within one record's geometry.
        let sit = ctx
            .visuals
            .get(&item)
            .and_then(|v| v.seat.as_ref()?.actor_bone.as_deref())
            .and_then(|bone| {
                let node = mesh
                    .as_ref()
                    .and_then(|m| m.helpers.get(&bone.to_ascii_lowercase()));
                if node.is_none() {
                    warn!(%item, bone, "seat actor bone not in its geometry");
                }
                node
            })
            .map(|node| mul(&transform, node));
        let child_helpers = mesh.map(|m| m.helpers).unwrap_or_default();
        out.push(Placement {
            path: path.clone(),
            item,
            transform,
            bounds,
            sit,
        });
        place(
            ctx,
            &m.children,
            Some(&item),
            &format!("{path}/"),
            &transform,
            &child_helpers,
            meshes,
            out,
        );
    }
}

/// What [`place`] reads from, unchanged down the loadout tree.
struct PlaceContext<'a> {
    vehicles: &'a Vehicles,
    visuals: &'a Visuals,
    paths: &'a GeometryPaths,
    assets: &'a AssetSource,
}

/// A port offset as authored: position, then CryEngine `Ang3` degrees
/// (rotation = Rz · Ry · Rx).
fn offset(position: [f32; 3], [x, y, z]: [f32; 3]) -> Transform {
    let (sx, cx) = x.to_radians().sin_cos();
    let (sy, cy) = y.to_radians().sin_cos();
    let (sz, cz) = z.to_radians().sin_cos();
    [
        [
            cy * cz,
            sx * sy * cz - cx * sz,
            cx * sy * cz + sx * sz,
            position[0],
        ],
        [
            cy * sz,
            sx * sy * sz + cx * cz,
            cx * sy * sz - sx * cz,
            position[1],
        ],
        [-sy, sx * cy, cx * cy, position[2]],
    ]
}

/// The inverse of a rigid transform (rotation transposed).
fn invert(m: &Transform) -> Transform {
    let mut o = [[0.0; 4]; 3];
    for r in 0..3 {
        for c in 0..3 {
            o[r][c] = m[c][r];
        }
        o[r][3] = -(o[r][0] * m[0][3] + o[r][1] * m[1][3] + o[r][2] * m[2][3]);
    }
    o
}

/// The pose a seated item rests in: the end of the clip its Mannequin
/// database plays for the `SeatState` fragment tagged `Retract` (its start
/// when played backwards). `None` for an item without one.
///
/// Mannequin names fragments and clips by string; there is no typed path
/// from the record to the clip. Which state is active while seated is the
/// game's logic, not data: `Retract` is what a seated actor's measured eye
/// matches (the Golem's seat rests retracted in its bind pose, the GAMA
/// Hyun's is bound deployed, lowered out of the ship for boarding).
fn seated_pose(ctx: &PlaceContext, item: &Guid, geometry: &str) -> Option<(AnimationClip, f32)> {
    let adb = ctx.visuals.get(item)?.animation_database.as_deref()?;
    let (clip, speed) = fragment_clip(ctx.assets, adb, geometry, |adb| {
        adb.fragment("SeatState", "Retract")
    })?;
    let frame = if speed < 0.0 {
        0.0
    } else {
        f32::from(clip.last_frame())
    };
    debug!(geometry, clip = %clip.name, frame, "seat posed retracted");
    Some((clip, frame))
}

/// The first clip of the fragment `pick` takes from the Mannequin database
/// `adb`, for a model whose clips its `.chrparams` lists, and the speed the
/// fragment plays it at. `None` when there is no such fragment, or (with a
/// warning) when a file on the way cannot be read.
fn fragment_clip(
    assets: &AssetSource,
    adb: &str,
    geometry: &str,
    pick: impl Fn(&AnimationDatabase) -> Option<&Fragment>,
) -> Option<(AnimationClip, f32)> {
    let database = match AnimationDatabase::read(assets, &AnimationDatabase::record_path(adb)) {
        Ok(a) => a,
        Err(error) => {
            warn!(adb, %error, "animation database unreadable; left in its bind pose");
            return None;
        }
    };
    let play = pick(&database)?.layers.first()?.first()?;
    let params = match ChrParams::read(assets, &ChrParams::path_for(geometry)) {
        Ok(p) => p,
        Err(error) => {
            warn!(geometry, %error, "no chrparams; left in its bind pose");
            return None;
        }
    };
    match params.read_clip(assets, &play.name) {
        Ok(Some(clip)) => Some((clip, play.speed)),
        Ok(None) => {
            warn!(geometry, clip = %play.name, "clip not found; left in its bind pose");
            None
        }
        Err(error) => {
            warn!(geometry, clip = %play.name, %error, "clip unreadable; left in its bind pose");
            None
        }
    }
}

fn read_item(
    assets: &AssetSource,
    path: &str,
    pose: Option<&(AnimationClip, f32)>,
) -> Option<ItemMesh> {
    let mut g = MeshGeometry::read(assets, path).ok()?;
    if let Some((clip, frame)) = pose {
        let posed = clip.pose_nodes(&g.nodes, *frame);
        for (node, t) in g.nodes.iter_mut().zip(posed) {
            node.transform = t;
        }
    }
    let world = world_transforms(&g.nodes);
    let mut bounds: Option<Aabb> = None;
    for s in &g.submeshes {
        let m = s.node.map_or(&IDENTITY, |n| &world[n]);
        let range = s.first_index as usize..(s.first_index + s.index_count) as usize;
        for &i in &g.indices[range] {
            let p = apply(m, g.positions[i as usize]);
            match &mut bounds {
                Some(b) => b.grow(p),
                None => bounds = Some(Aabb { min: p, max: p }),
            }
        }
    }
    Some(ItemMesh {
        bounds,
        helpers: helper_map(&g, &world),
    })
}

/// The frame of each of a hull's item-port helper nodes (`hardpoint_*`) in
/// the ship's frame, keyed by lower-case port name: where the port sits
/// (the translation column) and how it faces (its +Y axis is the way a
/// thruster on it pushes). Empty without hull geometry or when the `.cga`
/// cannot be read (with a warning).
///
/// The hull is as the file has it, which is how it is drawn at rest. Some
/// have their engines turned down there; [`flight_frames`] has them as they
/// fly.
///
/// One `.cga` read per call; vehicles sharing [`Vehicle::geometry`] share
/// the result. The engine attaches an item port to the hull helper node
/// of the same name; no typed link exists, so this joins on the name
/// (scoped to one hull's nodes).
pub fn port_frames(assets: &AssetSource, vehicle: &Vehicle) -> HashMap<String, Transform> {
    frames(assets, vehicle, None)
}

/// [`port_frames`] with the hull as it flies: the start of the clip its
/// Mannequin database plays for the `VTOL` fragment, which turns the engines
/// down (the Terrapin, the Reliants and the Prowlers are drawn with them
/// down). A hull without that fragment is as the file has it. What
/// [`Flight::compute`](crate::Flight::compute) takes.
///
/// Mannequin names fragments by string; there is no typed path from the
/// record to the clip.
pub fn flight_frames(assets: &AssetSource, vehicle: &Vehicle) -> HashMap<String, Transform> {
    fn vtol(adb: &AnimationDatabase) -> Option<&Fragment> {
        (adb.fragments.iter()).find(|f| f.id.eq_ignore_ascii_case("VTOL") && f.tags.is_empty())
    }
    let pose = (vehicle.animation_database.as_deref())
        .zip(vehicle.geometry.as_deref())
        .and_then(|(adb, geometry)| fragment_clip(assets, adb, geometry, vtol))
        .map(|(clip, speed)| {
            let end = f32::from(clip.last_frame());
            (clip, if speed < 0.0 { end } else { 0.0 })
        });
    frames(assets, vehicle, pose)
}

fn frames(
    assets: &AssetSource,
    vehicle: &Vehicle,
    pose: Option<(AnimationClip, f32)>,
) -> HashMap<String, Transform> {
    let Some(path) = vehicle.geometry.as_deref() else {
        return HashMap::new();
    };
    let mut mesh = match Mesh::read(assets, path) {
        Ok(m) => m,
        Err(error) => {
            warn!(path, %error, "hull geometry unreadable; no port frames");
            return HashMap::new();
        }
    };
    if let Some((clip, frame)) = pose {
        let posed = clip.pose_nodes(&mesh.nodes, frame);
        for (node, t) in mesh.nodes.iter_mut().zip(posed) {
            node.transform = t;
        }
    }
    mesh.nodes
        .iter()
        .zip(world_transforms(&mesh.nodes))
        .map(|(n, w)| (n.name.to_ascii_lowercase(), w))
        .filter(|(name, _)| name.starts_with("hardpoint_"))
        .collect()
}

/// Every node's transform relative to the file's root.
fn world_transforms(nodes: &[MeshNode]) -> Vec<Transform> {
    let mut out: Vec<Option<Transform>> = vec![None; nodes.len()];
    for i in 0..nodes.len() {
        let mut chain = vec![i];
        let mut n = i;
        while let Some(p) = nodes[n].parent {
            if out[p].is_some() {
                break;
            }
            chain.push(p);
            n = p;
        }
        for &c in chain.iter().rev() {
            let local = nodes[c].transform;
            out[c] = Some(match nodes[c].parent {
                Some(p) => mul(out[p].as_ref().unwrap_or(&IDENTITY), &local),
                None => local,
            });
        }
    }
    out.into_iter().map(|t| t.unwrap_or(IDENTITY)).collect()
}

/// Lower-case node name to its transform, for the nodes ports attach to.
fn helper_map(g: &MeshGeometry, world: &[Transform]) -> HashMap<String, Transform> {
    g.nodes
        .iter()
        .zip(world)
        .map(|(n, w)| (n.name.to_ascii_lowercase(), *w))
        .collect()
}

/// `a × b`.
pub fn mul(a: &Transform, b: &Transform) -> Transform {
    let mut o = [[0.0; 4]; 3];
    for r in 0..3 {
        for c in 0..3 {
            o[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
        o[r][3] = a[r][0] * b[0][3] + a[r][1] * b[1][3] + a[r][2] * b[2][3] + a[r][3];
    }
    o
}

/// `m` applied to point `p`.
pub fn apply(m: &Transform, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|r| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `offset` is the matrix of `ang3_quaternion`, the scene's own reading
    /// of a port offset.
    #[test]
    fn offset_matches_the_scene_rotation() {
        for angles in [[-90.0, 0.0, 0.0], [77.5, 0.0, 0.0], [12.0, -35.0, 140.0]] {
            let [x, y, z, w] = sc_items_visuals::ang3_quaternion(angles);
            let q = [
                [
                    1.0 - 2.0 * (y * y + z * z),
                    2.0 * (x * y - z * w),
                    2.0 * (x * z + y * w),
                ],
                [
                    2.0 * (x * y + z * w),
                    1.0 - 2.0 * (x * x + z * z),
                    2.0 * (y * z - x * w),
                ],
                [
                    2.0 * (x * z - y * w),
                    2.0 * (y * z + x * w),
                    1.0 - 2.0 * (x * x + y * y),
                ],
            ];
            let m = offset([0.0; 3], angles);
            for r in 0..3 {
                for c in 0..3 {
                    assert!((m[r][c] - q[r][c]).abs() < 1e-5, "{angles:?} [{r}][{c}]");
                }
            }
        }
    }

    #[test]
    fn invert_undoes_a_rigid_transform() {
        let t = offset([0.3, -0.45, 0.2], [77.5, 10.0, -20.0]);
        let i = mul(&t, &invert(&t));
        for (r, row) in i.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                let want = if r == c { 1.0 } else { 0.0 };
                assert!((v - want).abs() < 1e-5);
            }
        }
    }
}
