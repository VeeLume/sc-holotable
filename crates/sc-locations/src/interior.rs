//! What stands inside a location ([`LocationInterior`]): the parts its
//! object containers place with their collision shapes, the entities (doors,
//! lifts, terminals, item spawners, rooms), the points where loot boxes and
//! plants spawn and the walkable floor, all in one frame, in metres.
//!
//! A `.socpak` places brushes and entities in its own frame and nests other
//! socpaks through the `<ChildObjectContainers>` list of its main `.xml`,
//! which this follows to the end. A child listed inside another child stands
//! in that child's frame. The entity of a nested container carries a `Pos`
//! too, but in a frame of its own (the level it was built in), so the list
//! is what places it. A few of those entities (245 on LIVE 5.0) also have a
//! `Scale` of about 1.01, which is not applied to what they nest.
//!
//! What an entity *is* (which class opens, which sells) is the caller's to
//! say: [`InteriorEntity::class`] is its `EntityClassDefinition`.
//!
//! ```no_run
//! use sc_extract::AssetSource;
//! use sc_locations::{InteriorRoot, LocationInterior};
//!
//! let install = sc_discovery::discover_primary()?;
//! let assets = AssetSource::from_install(&install)?;
//! let root = InteriorRoot::new(
//!     "objectcontainers/pu/loc/mod/pyro/station/ser/reststop_opendungeon/p2l4_contestedzone.socpak",
//! );
//! let site = LocationInterior::read(&assets, &[root], 5_000.0)?;
//! for brush in &site.brushes {
//!     for shape in &site.geometry[brush.geometry].shapes {
//!         let (_corners, _triangles) = shape.triangles();
//!     }
//! }
//! for floor in site.floors.iter().filter(|f| f.agent == 1) {
//!     println!("{}: {} triangles", site.entities[floor.area].name, floor.indices.len() / 3);
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::collections::HashMap;

use sc_extract::object_container::{self, Socpak, XmlNode};
use sc_extract::{
    AssetSource, Guid, Mesh, MeshNode, NavigationMesh, PhysicsProxies, ProxyKind, ProxyShape,
    Result,
};
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::nested::{Child, NestedContainers, children, main_member};
use crate::object_containers::{ObjectContainers, parallel_map, quat, vec3};
use crate::spawn_points::{SpawnPoint, slot_config};

/// A placement, 3 × 4 row-major: rotation and scale in the first three
/// columns, the position (m) in the fourth.
pub type Transform = [[f64; 4]; 3];

/// Not moved, not turned.
pub const IDENTITY: Transform = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// A socpak to read and where it stands in the site's frame. A station is
/// one; an outpost is one per piece
/// ([`ObjectContainers::interior_roots`](crate::ObjectContainers::interior_roots)).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteriorRoot {
    /// In any rendering ([`normalize_socpak_path`](crate::normalize_socpak_path)).
    pub socpak: String,
    pub name: String,
    /// The slot config of the area around it
    /// ([`InteriorContainer::slots`]), which no file of its own names.
    /// [`ObjectContainers::interior_roots`] sets it; for a socpak read by
    /// its path `LootPlacements::around` in `sc-loot` knows it.
    pub slots: Option<Guid>,
    pub transform: Transform,
}

impl InteriorRoot {
    /// `socpak` alone, its frame being the site's.
    pub fn new(socpak: impl Into<String>) -> Self {
        Self {
            socpak: socpak.into(),
            name: String::new(),
            slots: None,
            transform: IDENTITY,
        }
    }
}

/// Everything the socpaks of one location place. Indices point into the
/// lists of the same value. It owns all it holds: drop it before reading the
/// next location.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LocationInterior {
    /// Every placed container, parents before what they nest. The same
    /// socpak can stand in a site many times, once per entry.
    pub containers: Vec<InteriorContainer>,
    /// Every distinct geometry file the brushes place.
    pub geometry: Vec<InteriorGeometry>,
    pub brushes: Vec<InteriorBrush>,
    pub entities: Vec<InteriorEntity>,
    pub floors: Vec<InteriorFloor>,
    /// Every point where something spawns. What comes there is the slot
    /// config of the nearest container around it that has one
    /// ([`InteriorContainer::slots`]); `Lootables::spots` in `sc-loot`
    /// joins the two.
    pub spawn_points: Vec<InteriorSpawnPoint>,
    /// Files that could not be read (path, reason); what they hold is
    /// missing here.
    pub unread: Vec<(String, String)>,
}

/// One placed object container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteriorContainer {
    /// Its file ([`normalize_socpak_path`](crate::normalize_socpak_path)); `None` for a node that only
    /// groups others.
    pub socpak: Option<String>,
    /// The name of its entity (`ab_pyro_tank_004`), or of its
    /// [`InteriorRoot`].
    pub name: String,
    /// Its `EntityCryGUID`; `None` for a root.
    pub entity: Option<Guid>,
    /// What spawns at the points in it ([`slot_config`]), for a root as its
    /// [`InteriorRoot`] says; `None` for most, whose points belong to the
    /// container they are nested in.
    pub slots: Option<Guid>,
    /// The container it is nested in; `None` for a root.
    pub parent: Option<usize>,
    pub transform: Transform,
}

/// One geometry file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InteriorGeometry {
    /// Its path, lower-case with `/`.
    pub path: String,
    /// The socpak it is packed in, for one that is not in the archive
    /// itself.
    pub packed_in: Option<String>,
    /// What it collides with; empty for a part one walks through.
    pub shapes: Vec<CollisionShape>,
}

/// One collision shape of an [`InteriorGeometry`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollisionShape {
    pub kind: ProxyKind,
    /// m³, as the file states it.
    pub volume: f32,
    /// From the shape's own frame to the geometry file's.
    pub transform: Transform,
    pub shape: ProxyShape,
}

impl CollisionShape {
    /// Its closed triangle list ([`ProxyShape::triangles`]) in the geometry
    /// file's frame: apply [`InteriorBrush::transform`] to place it.
    pub fn triangles(&self) -> (Vec<[f32; 3]>, Vec<u32>) {
        let (mut positions, indices) = self.shape.triangles();
        for p in &mut positions {
            *p = apply(&self.transform, p.map(f64::from)).map(|x| x as f32);
        }
        (positions, indices)
    }
}

/// One placed piece of static geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InteriorBrush {
    /// Index into [`LocationInterior::geometry`].
    pub geometry: usize,
    /// Index into [`LocationInterior::containers`].
    pub container: usize,
    pub transform: Transform,
}

/// One [`SpawnPoint`] of a location, its transform in the site's frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteriorSpawnPoint {
    /// Index into [`LocationInterior::containers`].
    pub container: usize,
    pub point: SpawnPoint,
}

/// One placed entity. Those that place a container are
/// [`LocationInterior::containers`] instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteriorEntity {
    /// Index into [`LocationInterior::containers`].
    pub container: usize,
    /// Its `EntityCryGUID`, unique only within one placed container; `None`
    /// for one without.
    pub id: Option<Guid>,
    /// Its `EntityClassDefinition`; `None` for some engine classes.
    pub class: Option<Guid>,
    /// `EntityClass`, the name that goes with it (`Room`, `Ladder`).
    pub class_name: String,
    pub name: String,
    /// Its `Pos`, `Rotate` and `Scale`. An entity attached to another has
    /// its own full placement, too.
    pub transform: Transform,
    /// The geometry file it was given in place, as written. `None` leaves
    /// that to its class, whose record may name one (`GeometryPaths` in
    /// `sc-vehicles`).
    pub geometry: Option<String>,
    /// The tint palette it was given in place.
    pub palette: Option<String>,
    /// What it links to. A link to an entity that is not in the same socpak
    /// is left over from a copy and not listed.
    pub links: Vec<InteriorLink>,
    /// The space it covers, for an area.
    pub area: Option<InteriorArea>,
}

/// A link from one entity to another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteriorLink {
    pub kind: LinkKind,
    /// Index into [`LocationInterior::entities`].
    pub target: usize,
    /// As its author named it (`F00: OuterBtn -> Floor`), often a default
    /// such as `NewLink`.
    pub name: String,
}

/// What an [`InteriorLink`] is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkKind {
    /// `EntityLinks`: what it means is up to the class.
    Entity,
    /// `InteractionLinkController`: when `signal` happens here (`Request`),
    /// `action` happens there (`AscentRequest`). Which button calls which
    /// lift, which relay opens which door.
    Interaction { signal: String, action: String },
    /// `EnergyLinkXML`: power from one to the other.
    Energy,
}

/// The space an area entity covers and what the space belongs to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteriorArea {
    /// In the entity's frame: apply [`InteriorEntity::transform`].
    pub shape: AreaShape,
    /// The entities it is the area of, as indices into
    /// [`LocationInterior::entities`]. A `Room` has no shape of its own: it
    /// is the areas that list it.
    pub entities: Vec<usize>,
}

/// The shape of an [`InteriorArea`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AreaShape {
    Box {
        min: [f64; 3],
        max: [f64; 3],
    },
    /// An outline and how far it goes up from there. A `height` of 0 is
    /// what the file says; whether it means no limit is not verified.
    Outline {
        points: Vec<[f64; 3]>,
        height: f64,
    },
    Sphere {
        radius: f64,
    },
    Ellipsoid {
        radii: [f64; 3],
    },
    /// Along z, `half_height` each way.
    Cylinder {
        radius: f64,
        half_height: f64,
    },
    /// Three corners per triangle.
    Mesh {
        triangles: Vec<[[f64; 3]; 3]>,
    },
}

/// The walkable floor of one `NavigationArea` for one agent type
/// ([`NavigationMesh`]), placed in the site's frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InteriorFloor {
    /// The `NavigationArea`, as an index into [`LocationInterior::entities`].
    pub area: usize,
    /// [`NavigationMesh::agent`]. Most areas have type 1; a few have another
    /// one only.
    pub agent: u8,
    pub positions: Vec<[f32; 3]>,
    /// Triangle list.
    pub indices: Vec<u32>,
    /// Per triangle: those with the same number are connected.
    pub islands: Vec<u32>,
}

impl LocationInterior {
    /// Read `roots` and every socpak they nest. A container further than
    /// `reach` metres from the site's origin is left out with all it nests
    /// (a station's file can hold its surroundings, tens of kilometres
    /// wide); `f64::INFINITY` reads everything.
    ///
    /// Fails when the socpak of a root cannot be read; a nested one goes to
    /// [`unread`](Self::unread) instead.
    pub fn read(assets: &AssetSource, roots: &[InteriorRoot], reach: f64) -> Result<Self> {
        let mut nested = NestedContainers::descend(roots, reach, |socpak| {
            let (mut found, unread) = Contents::read(assets, socpak)?;
            Ok((std::mem::take(&mut found.children), found, unread))
        })?;
        let mut out = Self {
            containers: std::mem::take(&mut nested.containers),
            unread: std::mem::take(&mut nested.unread),
            ..Self::default()
        };
        let mut index = GeometryIndex::default();
        for container in 0..out.containers.len() {
            let Some(socpak) = out.containers[container].socpak.clone() else {
                continue;
            };
            if let Some(found) = nested.contents.get(&socpak) {
                out.place(container, &socpak, found, &mut index);
            }
        }
        out.read_geometry(assets);
        debug!(
            containers = out.containers.len(),
            brushes = out.brushes.len(),
            entities = out.entities.len(),
            geometry = out.geometry.len(),
            floors = out.floors.len(),
            spawn_points = out.spawn_points.len(),
            unread = out.unread.len(),
            "location interior"
        );
        Ok(out)
    }

    /// Add what the socpak of `container` holds itself.
    fn place(
        &mut self,
        container: usize,
        socpak: &str,
        found: &Contents,
        index: &mut GeometryIndex,
    ) {
        let base = self.containers[container].transform;
        for (path, transform) in &found.brushes {
            let packed = found.packed.get(path);
            let key = (packed.map(|_| socpak.to_string()), path.clone());
            let geometry = *index.0.entry(key).or_insert_with_key(|(packed_in, path)| {
                self.geometry.push(InteriorGeometry {
                    path: path.clone(),
                    packed_in: packed_in.clone(),
                    shapes: packed.cloned().unwrap_or_default(),
                });
                self.geometry.len() - 1
            });
            self.brushes.push(InteriorBrush {
                geometry,
                container,
                transform: compose(&base, transform),
            });
        }
        for point in &found.spawn_points {
            self.spawn_points.push(InteriorSpawnPoint {
                container,
                point: SpawnPoint {
                    transform: compose(&base, &point.transform),
                    ..point.clone()
                },
            });
        }
        let first = self.entities.len();
        for entity in &found.entities {
            let mut entity = entity.clone();
            entity.container = container;
            entity.transform = compose(&base, &entity.transform);
            for link in &mut entity.links {
                link.target += first;
            }
            for i in entity.area.iter_mut().flat_map(|a| &mut a.entities) {
                *i += first;
            }
            self.entities.push(entity);
        }
        for (area, mesh) in &found.floors {
            let at = &self.entities[first + area].transform;
            self.floors.push(InteriorFloor {
                area: first + area,
                agent: mesh.agent,
                positions: (mesh.positions.iter())
                    .map(|p| apply(at, p.map(f64::from)).map(|x| x as f32))
                    .collect(),
                indices: mesh.triangles.iter().flat_map(|t| t.vertices).collect(),
                islands: mesh.triangles.iter().map(|t| t.island).collect(),
            });
        }
    }

    /// Read the shapes of every geometry that is in the archive.
    fn read_geometry(&mut self, assets: &AssetSource) {
        let read = parallel_map(&self.geometry, |g| match g.packed_in {
            Some(_) => Ok(None),
            None => (assets.read_data(&g.path))
                .and_then(|file| shapes(&file))
                .map(Some),
        });
        for (g, read) in self.geometry.iter_mut().zip(read) {
            match read {
                Ok(Some(shapes)) => g.shapes = shapes,
                Ok(None) => {}
                Err(error) => self.unread.push((g.path.clone(), error.to_string())),
            }
        }
    }
}

/// `(packed in, path)` → index into [`LocationInterior::geometry`].
#[derive(Default)]
struct GeometryIndex(HashMap<(Option<String>, String), usize>);

/// What one socpak holds, in its own frame.
#[derive(Default)]
struct Contents {
    /// Parents before their children.
    children: Vec<Child>,
    brushes: Vec<(String, Transform)>,
    /// `container` is not set yet; links count from this socpak's first
    /// entity.
    entities: Vec<InteriorEntity>,
    /// With the index of the `NavigationArea`.
    floors: Vec<(usize, NavigationMesh)>,
    spawn_points: Vec<SpawnPoint>,
    /// The shapes of the geometry files packed in it, by brush path.
    packed: HashMap<String, Vec<CollisionShape>>,
}

impl Contents {
    /// With the files in it that could not be read.
    fn read(assets: &AssetSource, socpak: &str) -> Result<(Self, Vec<(String, String)>)> {
        let mut out = Self::default();
        let mut unread = Vec::new();
        let mut pak = Socpak::open(assets.read_data(socpak)?)?;
        let main = main_member(socpak);
        let mut trees = Vec::new();
        let mut meshes = Vec::new();
        let mut files: HashMap<String, Vec<u8>> = HashMap::new();
        for i in 0..pak.len() {
            let member = pak.name(i).unwrap_or_default();
            let member = member.replace('\\', "/").to_ascii_lowercase();
            let is_main = member == main;
            let is_geometry = member.ends_with(".cgf") || member.ends_with(".cga");
            let is_soc = member.ends_with(".soc");
            let is_cooked = member.ends_with(ObjectContainers::SLOT_SPAWN_POINTS);
            let is_known = is_main || is_geometry || is_soc || is_cooked;
            if !(is_known || member.ends_with(".entxml")) {
                continue;
            }
            let mut read = || -> Result<()> {
                let bytes = pak.read(i)?;
                if is_geometry {
                    files.insert(member.clone(), bytes);
                    return Ok(());
                }
                let tree = object_container::decode(&bytes)?;
                if is_main {
                    out.children = tree.as_ref().map(children).unwrap_or_default();
                    return Ok(());
                }
                for entity in tree.iter().flat_map(|t| t.find_all("Entity")) {
                    out.spawn_points.extend(SpawnPoint::of(&member, entity));
                }
                if is_cooked {
                    return Ok(());
                }
                trees.extend(tree);
                if is_soc {
                    for set in object_container::included_objects(&bytes)? {
                        for o in &set.objects {
                            if let Some(path) = set.geometry.get(o.geometry) {
                                let path = brush_path(path);
                                let transform = o.transform.map(|r| r.map(f64::from));
                                out.brushes.push((path, transform));
                            }
                        }
                    }
                    meshes.extend(NavigationMesh::read_all(&bytes)?);
                }
                Ok(())
            };
            if let Err(error) = read() {
                warn!(socpak, member, %error, "object container member unreadable");
                unread.push((format!("{socpak}:{member}"), error.to_string()));
            }
        }
        let ids = out.add_entities(&trees);
        for mesh in meshes {
            match ids.get(&mesh.area) {
                Some(&area) => out.floors.push((area, mesh)),
                None => warn!(socpak, area = %mesh.area, "a floor without its navigation area"),
            }
        }
        out.read_packed(socpak, &files, &mut unread);
        Ok((out, unread))
    }

    /// Add the entities of `trees`; returns where each `EntityCryGUID` went.
    fn add_entities(&mut self, trees: &[XmlNode]) -> HashMap<Guid, usize> {
        let mut nested: HashMap<Guid, Option<Guid>> = (self.children.iter())
            .filter_map(|c| Some((c.entity?, None)))
            .collect();
        for e in trees.iter().flat_map(|t| t.find_all("Entity")) {
            if let Some(slots) = guid(e.attr("EntityCryGUID")).and_then(|id| nested.get_mut(&id)) {
                *slots = slots.or_else(|| slot_config(e));
            }
        }
        for c in &mut self.children {
            c.slots = c.entity.and_then(|id| *nested.get(&id)?);
        }
        // An area's list of entities holds `Entity` nodes, too: only those
        // with a class are placed.
        let nodes: Vec<(&XmlNode, &str, Option<Guid>)> = (trees.iter())
            .flat_map(|t| t.find_all("Entity"))
            .filter_map(|e| Some((e, e.attr("EntityClass")?, guid(e.attr("EntityCryGUID")))))
            .filter(|(_, _, id)| id.is_none_or(|id| !nested.contains_key(&id)))
            .collect();
        let mut ids = HashMap::new();
        for (i, (_, _, id)) in nodes.iter().enumerate() {
            if let Some(id) = id {
                ids.entry(*id).or_insert(i);
            }
        }
        for (e, class_name, id) in nodes {
            let mut links = Vec::new();
            for tag in LINKS {
                for l in e.children_named(tag).flat_map(|l| l.children_named("Link")) {
                    let target = guid(l.attr("TargetCryGUID")).and_then(|id| ids.get(&id));
                    let Some(&target) = target else {
                        continue;
                    };
                    let name = l.attr("Name").or_else(|| l.attr("NAME"));
                    links.push(InteriorLink {
                        kind: link_kind(tag, l),
                        target,
                        name: name.unwrap_or_default().to_string(),
                    });
                }
            }
            self.entities.push(InteriorEntity {
                container: 0,
                id,
                class: guid(e.attr("EntityClassGUID")),
                class_name: class_name.to_string(),
                name: e.attr("Name").unwrap_or_default().to_string(),
                transform: parse_transform(e.attr("Pos"), e.attr("Rotate"), e.attr("Scale")),
                geometry: geometry(e),
                palette: (e.children_named("RenderProxy"))
                    .find_map(|r| r.attr("Palette"))
                    .filter(|p| !p.is_empty())
                    .map(str::to_string),
                links,
                area: area(e, &ids),
            });
        }
        ids
    }

    /// Read the shapes of the brushes whose geometry is in `files`, the
    /// socpak's own members.
    fn read_packed(
        &mut self,
        socpak: &str,
        files: &HashMap<String, Vec<u8>>,
        unread: &mut Vec<(String, String)>,
    ) {
        let folder = socpak.rsplit_once('/').map_or("", |(folder, _)| folder);
        for (path, _) in &self.brushes {
            if self.packed.contains_key(path) {
                continue;
            }
            let member = (path.strip_prefix("data/").unwrap_or(path))
                .strip_prefix(folder)
                .map(|p| p.trim_start_matches('/'));
            let Some(file) = member.and_then(|m| files.get(m)) else {
                continue;
            };
            let shapes = shapes(file).unwrap_or_else(|error| {
                unread.push((path.clone(), error.to_string()));
                Vec::new()
            });
            self.packed.insert(path.clone(), shapes);
        }
    }
}

/// A brush's geometry path, lower-case with `/`. That of a file packed in
/// the socpak has a doubled one before `brush`.
fn brush_path(raw: &str) -> String {
    let path = raw.replace('\\', "/").to_ascii_lowercase();
    path.replace("//", "/")
}

/// Where an entity keeps its links.
const LINKS: [&str; 3] = ["EntityLinks", "InteractionLinkController", "EnergyLinkXML"];

/// What a link in the list `tag` is for.
fn link_kind(tag: &str, link: &XmlNode) -> LinkKind {
    let slot = |key: &str| link.attr(key).unwrap_or_default().to_string();
    match tag {
        "InteractionLinkController" => LinkKind::Interaction {
            signal: slot("SourceSlotName"),
            action: slot("TargetSlotName"),
        },
        "EnergyLinkXML" => LinkKind::Energy,
        _ => LinkKind::Entity,
    }
}

/// The collision shapes of a geometry file.
fn shapes(file: &[u8]) -> Result<Vec<CollisionShape>> {
    let proxies = PhysicsProxies::parse(file)?.proxies;
    let nodes = if proxies.iter().any(|p| p.node.is_some()) {
        Mesh::parse(file, None)?.nodes
    } else {
        Vec::new()
    };
    Ok(proxies
        .into_iter()
        .map(|p| CollisionShape {
            kind: p.kind,
            volume: p.volume,
            transform: node_transform(&nodes, p.node),
            shape: p.shape,
        })
        .collect())
}

/// From a node's frame to its file's.
fn node_transform(nodes: &[MeshNode], node: Option<usize>) -> Transform {
    let up = |n: &&MeshNode| n.parent.and_then(|p| nodes.get(p));
    std::iter::successors(node.and_then(|n| nodes.get(n)), up).fold(IDENTITY, |m, n| {
        compose(&n.transform.map(|r| r.map(f64::from)), &m)
    })
}

/// The geometry file an entity was given in place.
fn geometry(e: &XmlNode) -> Option<String> {
    let resource = e.find_all("EntityGeometryResource");
    e.attr("Geometry")
        .filter(|g| !g.is_empty())
        .or_else(|| {
            resource
                .flat_map(|r| r.find_all("Geometry"))
                .filter_map(|g| g.attr("path"))
                .find(|p| !p.is_empty())
        })
        .map(str::to_string)
}

/// The space an entity covers. Its component is the one with `<Segment>`s
/// and is often written twice, the same both times.
fn area(e: &XmlNode, ids: &HashMap<Guid, usize>) -> Option<InteriorArea> {
    let component = (e.children.iter()).find(|c| c.children_named("Segment").next().is_some())?;
    let segment = component.children_named("Segment").next()?;
    let number = |key: &str| segment.attr(key).and_then(|v| v.trim().parse::<f64>().ok());
    let shape = match segment.attr("Type")? {
        "Box" => AreaShape::Box {
            min: vec3(segment.attr("BoxMin")?)?,
            max: vec3(segment.attr("BoxMax")?)?,
        },
        "Shape" => AreaShape::Outline {
            points: (segment.children_named("Points"))
                .flat_map(|p| p.children_named("Point"))
                .filter_map(|p| vec3(p.attr("Pos")?))
                .collect(),
            height: number("Height").unwrap_or_default(),
        },
        "Sphere" => AreaShape::Sphere {
            radius: number("SphereRadius")?,
        },
        "Ellipsoid" => AreaShape::Ellipsoid {
            radii: vec3(segment.attr("EllipsoidRadii")?)?,
        },
        "Cylinder" => AreaShape::Cylinder {
            radius: number("CylinderRadius")?,
            half_height: number("CylinderHalfHeight")?,
        },
        // The only kind with several segments, each moved.
        "Trimesh" => AreaShape::Mesh {
            triangles: (component.children_named("Segment"))
                .flat_map(segment_triangles)
                .collect(),
        },
        other => {
            warn!(shape = other, "unknown area shape");
            return None;
        }
    };
    let list = component.children_named("Entities");
    Some(InteriorArea {
        shape,
        entities: (list.flat_map(|l| l.children_named("Entity")))
            .filter_map(|x| ids.get(&guid(x.attr("EntityCryGUID"))?).copied())
            .collect(),
    })
}

/// The triangles of a `Trimesh` segment in the entity's frame.
fn segment_triangles(segment: &XmlNode) -> Vec<[[f64; 3]; 3]> {
    let transform = spelled_transform(segment.attr("transform_ls").unwrap_or_default());
    let points: Vec<[f64; 3]> = (segment.children_named("Point"))
        .filter_map(|p| vec3(p.attr("pos")?))
        .map(|p| apply(&transform, p))
        .collect();
    points.as_chunks().0.to_vec()
}

/// `Q : w,x,y,z | T : x,y,z`
pub(crate) fn spelled_transform(raw: &str) -> Transform {
    let part = |key: &str| {
        let mut values = raw.split('|').filter_map(|p| p.trim().strip_prefix(key));
        values.next().map(|v| v.trim_start_matches([' ', ':']))
    };
    parse_transform(part("T"), part("Q"), None)
}

pub(crate) fn guid(raw: Option<&str>) -> Option<Guid> {
    let raw = raw?.trim().trim_matches(['{', '}']);
    raw.parse().ok().filter(|g: &Guid| !g.is_empty())
}

/// A position, a quaternion `w,x,y,z` and a scale, as the files' attributes
/// write them (`1.5,0,-2`). One that is missing or not numbers changes nothing.
pub fn parse_transform(
    position: Option<&str>,
    rotation: Option<&str>,
    scale: Option<&str>,
) -> Transform {
    transform(
        position.and_then(vec3).unwrap_or_default(),
        rotation.and_then(quat).unwrap_or([1.0, 0.0, 0.0, 0.0]),
        scale.and_then(vec3).unwrap_or([1.0; 3]),
    )
}

/// Scaled, then turned by the quaternion `(w, x, y, z)`, then moved.
pub(crate) fn transform(position: [f64; 3], rotation: [f64; 4], scale: [f64; 3]) -> Transform {
    let length = rotation.iter().map(|v| v * v).sum::<f64>().sqrt();
    let [w, x, y, z] = if length > 0.0 {
        rotation.map(|v| v / length)
    } else {
        [1.0, 0.0, 0.0, 0.0]
    };
    let turn = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            if c == 3 {
                position[r]
            } else {
                turn[r][c] * scale[c]
            }
        })
    })
}

/// A placement `b` in the frame of `a`, in the frame `a` is in.
pub fn compose(a: &Transform, b: &Transform) -> Transform {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let moved = if c == 3 { a[r][3] } else { 0.0 };
            moved + (0..3).map(|k| a[r][k] * b[k][c]).sum::<f64>()
        })
    })
}

fn apply(m: &Transform, p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| m[r][3] + (0..3).map(|k| m[r][k] * p[k]).sum::<f64>())
}

/// The way back from a placement without scale.
pub(crate) fn invert(m: &Transform) -> Transform {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            if c == 3 {
                -(0..3).map(|k| m[k][r] * m[k][3]).sum::<f64>()
            } else {
                m[c][r]
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements_compose_and_invert() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        // A quarter turn to the left, then 10 m along x.
        let a = transform([10.0, 0.0, 0.0], [half, 0.0, 0.0, half], [1.0; 3]);
        let b = transform([1.0, 0.0, 2.0], [1.0, 0.0, 0.0, 0.0], [2.0; 3]);
        let close = |p: [f64; 3], q: [f64; 3]| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-9);
        assert!(close(apply(&b, [1.0, 0.0, 0.0]), [3.0, 0.0, 2.0]));
        assert!(close(
            apply(&compose(&a, &b), [1.0, 0.0, 0.0]),
            [10.0, 3.0, 2.0]
        ));
        let back = apply(&invert(&a), apply(&a, [4.0, 5.0, 6.0]));
        assert!(close(back, [4.0, 5.0, 6.0]));
    }

    #[test]
    fn a_packed_brush_has_one_slash() {
        let raw = "Data\\ObjectContainers\\x\\a//Brush/designer_5.cgf";
        assert_eq!(
            brush_path(raw),
            "data/objectcontainers/x/a/brush/designer_5.cgf"
        );
    }
}
