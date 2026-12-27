//! `sc-extract`: the file readers.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use sc_extract::generated::{EItemType, ELightType};
use sc_extract::object_container::{self, included_objects};
use sc_extract::{
    AnimationClips, ContainerLights, Error, IncludedObjects, Material, Mesh, MeshGeometry,
    MeshNode, NavigationMesh, PhysicsProxies, ProxyKind, ProxyShape, RecordCollection, Skeleton,
    VehicleDefinition, XmlNode, node_transforms,
};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("extract::placements", placements),
    ("extract::container_lights", container_lights),
    ("extract::mesh_placement", mesh_placement),
    ("extract::second_uv_set", second_uv_set),
    ("extract::material_glow", material_glow),
    ("extract::mesh_levels", mesh_levels),
    ("extract::mesh_shape_read", mesh_shape_read),
    ("extract::physics_proxies", physics_proxies),
    ("extract::navigation", navigation),
    ("extract::vehicle_xml", vehicle_xml),
    ("extract::clip_names", clip_names),
    ("extract::record_paths", record_paths),
];

/// The folder a building set or ship keeps its files in.
fn folder(path: &str) -> String {
    let path = path.to_ascii_lowercase().replace('\\', "/");
    let path = path.strip_prefix("data/").unwrap_or(&path);
    path.split('/').take(4).collect::<Vec<_>>().join("/")
}

/// Every placement's material and palette is one its chunk lists, which a
/// wrong record size or offset would break within a few records.
fn placements(w: &World) -> Outcome {
    let found = w.each_soc("placements", 12, |soc| {
        let sets = included_objects(soc);
        if let Err(e) = &sets
            && e.to_string().contains("unknown")
        {
            return Err(e.to_string());
        }
        let mut n = [0usize; 4];
        for set in sets.iter().flatten() {
            for o in &set.objects {
                let geometry = (set.geometry.get(o.geometry)).ok_or("no such geometry")?;
                n[0] += 1;
                n[1] += usize::from(o.palette.is_some());
                if let Some(p) = o.palette
                    && p >= set.palettes.len()
                {
                    return Err(format!("palette {p} of {}", set.palettes.len()));
                }
                if let Some(m) = o.material {
                    let of = set.materials.len();
                    let material = (set.materials.get(m)).ok_or(format!("material {m} of {of}"))?;
                    n[2] += 1;
                    n[3] += usize::from(folder(material) == folder(geometry));
                }
            }
        }
        Ok(n)
    })?;
    let mut sum = [0usize; 4];
    for n in &found {
        (0..4).for_each(|i| sum[i] += n[i]);
    }
    let [all, palettes, materials, near] = sum;
    assert!(all > 100_000, "only {all} placements");
    assert!(materials * 3 > all, "{materials} of {all} have a material");
    assert!(
        near * 2 > materials,
        "{near} of {materials} from its folder"
    );

    // Version 8, whose records with all-zero indices were once misread.
    let old = "objectcontainers/pu/surfaceop/ht/delta/mod_surfaceop_ht_delta_a/mod_surfaceop_large_000_a.socpak";
    let most = w
        .socs(old)?
        .iter()
        .filter_map(|soc| included_objects(soc).ok())
        .flatten()
        .map(|set: IncludedObjects| set.objects.len())
        .max();
    assert_eq!(most, Some(580), "{old}");
    Ok(format!(
        "{all} placements, {materials} with a material ({near} from the geometry's folder), {palettes} with a palette"
    ))
}

/// Every light component of a container is read once.
fn container_lights(w: &World) -> Outcome {
    let found = w.each_soc("container lights", 12, |soc| {
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        let Ok(Some(root)) = object_container::decode(soc) else {
            return Ok(([0; 2], kinds));
        };
        let lights = ContainerLights::read(&root);
        // One without a type only links the light to a fire area.
        let count = |tag: &str| {
            let typed = |n: &&XmlNode| n.attr("__type").is_some();
            root.find_all(tag).filter(typed).count()
        };
        let read = [lights.lamps.len(), lights.probes.len()];
        let there = [
            count("EntityComponentLight"),
            count("EntityComponentEnvironmentLight"),
        ];
        if read != there {
            return Err(format!("{read:?} lamps and probes read of {there:?}"));
        }
        for lamp in &lights.lamps {
            let kind = lamp.kind.as_dcb_str();
            let known = !matches!(lamp.kind, ELightType::Unrecognized(_));
            if !(known || kind == "<Uninitialized>") || lamp.default.intensity < 0.0 {
                return Err(format!("{lamp:?}"));
            }
            *kinds.entry(kind.into()).or_default() += 1;
        }
        Ok((read, kinds))
    })?;
    let (mut sum, mut kinds) = ([0usize; 2], BTreeMap::<String, usize>::new());
    for (n, k) in found {
        sum = [sum[0] + n[0], sum[1] + n[1]];
        k.into_iter()
            .for_each(|(k, n)| *kinds.entry(k).or_default() += n);
    }
    assert!(sum[0] > 20_000 && sum[1] > 500, "only {sum:?}");
    Ok(format!("{} lamps {kinds:?}, {} probes", sum[0], sum[1]))
}

/// Ship geometry files with one of these endings, `step` apart.
fn ship_files(w: &World, endings: &[&str], step: usize) -> Vec<String> {
    let mut files: Vec<String> = (w.assets)
        .find(|n| {
            let n = n.to_ascii_lowercase().replace('\\', "/");
            n.contains("objects/spaceships/ships/") && endings.iter().any(|e| n.ends_with(e))
        })
        .map(|e| e.name.to_string())
        .collect();
    files.sort();
    files.into_iter().step_by(step).collect()
}

/// Some ship meshes have a second UV set, one pair per vertex, never the
/// first set again.
fn second_uv_set(w: &World) -> Outcome {
    let files = ship_files(w, &[".cga", ".cgf"], 80);
    let (mut read, mut with) = (0, 0);
    for file in &files {
        let Ok(g) = MeshGeometry::read(&w.assets, file) else {
            continue;
        };
        read += 1;
        if g.uvs2.is_empty() {
            continue;
        }
        with += 1;
        assert_eq!(g.uvs2.len(), g.positions.len(), "{file}");
        assert_ne!(g.uvs2, g.uvs, "{file}");
        assert!(g.uvs2.iter().flatten().all(|v| v.is_finite()), "{file}");
    }
    assert!(with * 50 > read, "{with} of {read} meshes");
    Ok(format!("{with} of {read} ship meshes have one"))
}

/// Meshes are drawn inside the model box their stream file states, whether
/// their node counts or not, and a collision shape is where the mesh is.
/// Only files whose two placements differ can tell.
fn mesh_placement(w: &World) -> Outcome {
    type Bounds = [[f32; 3]; 2];
    let file = |p: &str| (p.ends_with(".cgf") || p.ends_with(".cga")) && !p.contains("_lod");
    let files: Vec<String> = (w.assets.find(|p| file(&p.to_ascii_lowercase())))
        .map(|e| e.name.to_string())
        .step_by(25)
        .collect();
    let grow = |b: Option<Bounds>, p: [f32; 3]| {
        let [low, high] = b.unwrap_or([p, p]);
        Some([
            std::array::from_fn(|k| low[k].min(p[k])),
            std::array::from_fn(|k| high[k].max(p[k])),
        ])
    };
    let (mut ignored, mut placed, mut shaped) = (0, 0, 0);
    let (mut wrong, mut wrong_shape) = (Vec::new(), Vec::new());
    for path in &files {
        // The streams are the slow part to read: only where a node moves.
        let bytes = w.assets.read_data(path)?;
        let Ok(g) = MeshGeometry::parse(&bytes, None) else {
            continue;
        };
        let moved =
            |n: &MeshNode| (0..3).any(|r| (0..4).any(|c| n.transform[r][c] != f32::from(r == c)));
        if !g.nodes.iter().any(moved) {
            continue;
        }
        let Ok(streams) = w.assets.read_data(&format!("{path}m")) else {
            continue;
        };
        let (Ok(mut g), Some(stated)) = (
            MeshGeometry::parse(&bytes, Some(&streams)),
            model_box(&streams),
        ) else {
            continue;
        };
        let world = node_transforms(&g.nodes);
        let ignores = g.ignores_nodes;
        let drawn = g.bounds();
        g.ignores_nodes = !ignores;
        let (Some(drawn), Some(other)) = (drawn, g.bounds()) else {
            continue;
        };
        let size = (0..3)
            .map(|k| drawn[1][k] - drawn[0][k])
            .fold(0.01, f32::max);
        let near = |a: &Bounds, b: &Bounds, part: f32| {
            let mut pairs = a.iter().flatten().zip(b.iter().flatten());
            pairs.all(|(a, b)| (a - b).abs() < part * size)
        };
        // The box also covers what is not drawn, so some fit neither way.
        match (near(&stated, &drawn, 0.01), near(&stated, &other, 0.01)) {
            (true, false) if ignores => ignored += 1,
            (true, false) => placed += 1,
            (false, true) => wrong.push(path),
            _ => {}
        }
        let shapes = PhysicsProxies::parse(&bytes)?.proxies;
        let shape = (shapes.iter().filter(|p| p.kind.hits_rays()))
            .flat_map(|p| {
                let m = p.node.map(|n| world[n]);
                let corners = p.shape.triangles().0;
                corners.into_iter().map(move |q| match m {
                    Some(m) => std::array::from_fn(|r| {
                        m[r][3] + (0..3).map(|k| m[r][k] * q[k]).sum::<f32>()
                    }),
                    None => q,
                })
            })
            .fold(None, grow);
        if let Some(shape) = shape {
            match (near(&shape, &drawn, 0.1), near(&shape, &other, 0.1)) {
                (true, false) => shaped += 1,
                (false, true) => wrong_shape.push(path),
                _ => {}
            }
        }
    }
    assert!(wrong.len() * 100 <= placed, "drawn elsewhere: {wrong:?}");
    assert!(
        wrong_shape.len() * 50 <= shaped,
        "shape elsewhere: {wrong_shape:?}"
    );
    assert!(ignored > 50 && placed > 50, "{ignored} and {placed}");
    Ok(format!(
        "{ignored} ignore their nodes, {placed} do not, {} the other way; {shaped} shapes on the mesh, {} not",
        wrong.len(),
        wrong_shape.len()
    ))
}

/// The box a stream file states for the whole model, at +24 of its
/// `IvoSkin2` chunk.
fn model_box(streams: &[u8]) -> Option<[[f32; 3]; 2]> {
    let word = |at: usize| Some(u32::from_le_bytes(*streams.get(at..)?.first_chunk()?));
    let (count, table) = (word(8)? as usize, word(12)? as usize);
    let entry = (0..count)
        .map(|i| table + i * 16)
        .find(|&e| word(e) == Some(0xB875_7777))?;
    let at = word(entry + 8)? as usize + 24;
    let corner = |at: usize| Some([word(at)?, word(at + 4)?, word(at + 8)?].map(f32::from_bits));
    Some([corner(at)?, corner(at + 12)?])
}

/// Ship materials carry a glow, though not each emissive one does.
fn material_glow(w: &World) -> Outcome {
    let (mut glows, mut unsaid) = (0, 0);
    for file in ship_files(w, &[".mtl"], 10) {
        let Ok(material) = Material::read(&w.assets, &file) else {
            continue;
        };
        for sub in &material.submaterials {
            let lit = sub.emissive.iter().any(|&c| c > 0.0);
            glows += usize::from(sub.glow.is_some_and(|g| g > 0.0));
            unsaid += usize::from(lit && sub.glow.is_none());
        }
    }
    assert!(glows > 100, "only {glows} glow");
    Ok(format!("{glows} glow, {unsaid} emissive without a glow"))
}

/// A detail level draws only nodes the full mesh has, keeps skin joints
/// inside the full skin's bones and says which level it is; asking past the
/// last one gives the coarsest. A capital hull, a ship, a weapon and a skin.
fn mesh_levels(w: &World) -> Outcome {
    const BEYOND: u8 = 20;
    let nodes = |g: &MeshGeometry| -> BTreeSet<usize> {
        g.submeshes.iter().filter_map(|s| s.node).collect()
    };
    let mut levels = Vec::new();
    for path in [
        "Objects/Spaceships/Ships/AEGS/Idris_Frigate/Exteriors/AEGS_Idris.cga",
        "Objects/Spaceships/Ships/AEGS/Gladius/AEGS_Gladius.cga",
        "objects/fps_weapons/weapons_v7/behr/rifle/p8ar/brfl_fps_behr_p8ar_citcon_body.cgf",
        "objects/characters/human/female_v2/armor/syfb/f_syfb_flightsuit_01.skin",
    ] {
        let full = MeshGeometry::read(&w.assets, path)?;
        assert_eq!(full.level, 0, "a plain read is the full mesh");
        let bones = if path.ends_with(".skin") {
            Some(Skeleton::read(&w.assets, path)?.bones.len())
        } else {
            None
        };
        let mut last = 0;
        for asked in 1..=BEYOND {
            let g = MeshGeometry::read_level(&w.assets, path, asked)?;
            assert!(g.level <= asked, "{path}: asked {asked}, got {}", g.level);
            if g.level == last {
                continue;
            }
            last = g.level;
            let what = format!("{path} level {asked}");
            assert_eq!(g.level, asked, "{path}: levels have no gaps here");
            assert_eq!(g.nodes, full.nodes, "{what}: nodes differ");
            assert!(nodes(&g).is_subset(&nodes(&full)), "{what}: another node");
            assert!(g.indices.len() < full.indices.len(), "{what}: not coarser");
            assert_eq!(g.uvs.len(), g.positions.len(), "{what}: uvs");
            if let Some(bones) = bones {
                assert_eq!(g.bone_weights.len(), g.positions.len(), "{what}: weights");
                let joints = g.bone_weights.iter().flat_map(|b| {
                    let used = b.joints.iter().zip(b.weights).filter(|(_, w)| *w > 0);
                    used.map(|(joint, _)| usize::from(*joint))
                });
                assert!(joints.max() < Some(bones), "{what}: a joint past {bones}");
            }
            let shape = MeshGeometry::read_shape_level(&w.assets, path, asked)?;
            assert_eq!(shape.level, asked);
            assert_eq!(shape.positions, g.positions, "{what}: shape read differs");
            assert!(shape.uvs.is_empty() && shape.bone_weights.is_empty());
        }
        let past = MeshGeometry::read_level(&w.assets, path, BEYOND)?;
        assert_eq!(past.level, last, "{path}: past the end gives the coarsest");
        levels.push(last);
    }
    Ok(format!("coarsest levels {levels:?}"))
}

/// What a shape read keeps equals the full read's, and the rest is empty.
fn mesh_shape_read(w: &World) -> Outcome {
    let mut vertices = 0;
    for path in [
        "objects/spaceships/power_plants/small_component/aegs/powr_aegs_s01_pl03.cga",
        "Objects/Spaceships/Ships/AEGS/Idris_Frigate/Exteriors/AEGS_Idris.cga",
    ] {
        let mut full = MeshGeometry::read(&w.assets, path)?;
        let shape = MeshGeometry::read_shape(&w.assets, path)?;
        vertices += full.positions.len();
        full.uvs.clear();
        full.uvs2.clear();
        full.colors.clear();
        full.tangents.clear();
        full.bone_weights.clear();
        assert!(shape == full, "{path}: the shape read differs");
    }
    Ok(format!("{vertices} vertices agree"))
}

/// The Constellation Mk V hull's collision shapes: every trimesh is closed
/// and encloses the volume its header states, every box measures it. The
/// Sakura Sun S3 power plant's box is turned in its node.
fn physics_proxies(w: &World) -> Outcome {
    let hull = "objects/spaceships/ships/rsi/constellation_mk5/exterior/rsi_constellation_mk5.cga";
    let nodes = Mesh::read(&w.assets, hull)?.nodes;
    let proxies = PhysicsProxies::read(&w.assets, hull)?.proxies;
    let (mut meshes, mut boxes, mut other) = (0, 0, 0);
    for p in proxies.iter().filter(|p| p.kind == ProxyKind::Default) {
        let name = p.node.map_or("<root>", |n| nodes[n].name.as_str());
        let off = |volume: f32| (volume - p.volume).abs() / p.volume.max(1.0);
        match &p.shape {
            ProxyShape::Mesh { .. } => {
                meshes += 1;
                let (pos, idx) = p.shape.triangles();
                assert_eq!(open_edges(&idx), 0, "{name} is not closed");
                assert!(off(volume(&pos, &idx).abs()) <= 1e-3, "{name}: volume");
                if name == "geo_body" {
                    assert_eq!(idx.len() / 3, 2808);
                }
            }
            ProxyShape::Box { half, .. } => {
                boxes += 1;
                let volume = 8.0 * half[0] * half[1] * half[2];
                assert!((volume - p.volume).abs() <= 1e-3, "{name}: volume");
            }
            _ => other += 1,
        }
    }
    assert_eq!((meshes, boxes, other), (22, 14, 0), "LIVE 4.10's hull");

    let plant = "objects/spaceships/power_plants/large_component/sasu/powr_sasu_s03_pl01.cga";
    let p = PhysicsProxies::read(&w.assets, plant)?;
    let Some(ProxyShape::Box { axes, half, .. }) = p.proxies.first().map(|x| &x.shape) else {
        return Err("no box on the power plant".into());
    };
    // Along the node's axes it spans the render bounds' half extents.
    for (k, want) in [1.496, 1.078, 0.955].into_iter().enumerate() {
        let extent: f32 = (0..3).map(|a| half[a] * axes[a][k].abs()).sum();
        assert!((extent - want).abs() < 1e-3, "axis {k}: {extent}");
    }
    Ok(format!("{meshes} closed meshes, {boxes} boxes"))
}

/// Volume of a closed triangle list (divergence theorem).
fn volume(p: &[[f32; 3]], idx: &[u32]) -> f32 {
    idx.chunks(3)
        .map(|t| {
            let [a, b, c] = [p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]];
            f64::from(
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]),
            ) / 6.0
        })
        .sum::<f64>() as f32
}

/// Edges not shared by exactly two triangles.
fn open_edges(idx: &[u32]) -> usize {
    let mut uses: HashMap<(u32, u32), u32> = HashMap::new();
    for t in idx.chunks(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    uses.values().filter(|&&n| n != 2).count()
}

/// The Constellation Mk V Centaurus as erkul and spviewer have it: 170,500
/// hull HP over 31 parts, a 45,000 HP vital body with 12 / 14 / 4 parts by
/// depth below it, 1,240,000 kg, and its stock hardpoints. Every other
/// vehicle's XML has parts.
fn vehicle_xml(w: &World) -> Outcome {
    let guid = w.entity("RSI_Constellation_Mk5_Centaurus")?;
    let record = w.vehicles().get(&guid).ok_or("no Centaurus")?;
    let ship = VehicleDefinition::read(&w.assets, &record.definition, &record.modification)?;
    assert_eq!(ship.hull_health(), 170_500.0);
    assert_eq!(ship.hull_mass(), Some(1_240_000.0));
    let with_hp = |p: &&sc_extract::VehiclePart| p.damage_max > 0.0;
    assert_eq!(ship.parts.iter().filter(with_hp).count(), 31);
    let body = (ship.parts.iter().position(|p| p.name == "geo_body")).ok_or("no geo_body")?;
    assert_eq!(ship.parts[body].damage_max, 45_000.0);
    let mut by_depth: BTreeMap<usize, (u32, f32)> = BTreeMap::new();
    for part in ship.parts.iter().filter(with_hp) {
        let up = |at: &usize| ship.parts[*at].parent;
        if let Some(depth) = std::iter::successors(part.parent, up).position(|p| p == body) {
            let slot = by_depth.entry(depth + 1).or_default();
            *slot = (slot.0 + 1, slot.1 + part.damage_max);
        }
    }
    let split: Vec<u32> = by_depth.values().map(|&(n, _)| n).collect();
    assert_eq!(split, [12, 14, 4]);
    assert_eq!((by_depth[&1].1, by_depth[&3].1), (115_300.0, 8_000.0));
    for (name, ty, size) in [
        ("hardpoint_gun_s5_front_left", EItemType::WeaponGun, 5),
        ("hardpoint_shield_generator_01", EItemType::Shield, 3),
        ("hardpoint_power_plant_01", EItemType::PowerPlant, 2),
        ("hardpoint_cooler_01", EItemType::Cooler, 2),
    ] {
        let port = ship.part(name).and_then(|p| p.port.as_ref()).ok_or(name)?;
        assert!(port.types.iter().any(|t| t.item_type == ty), "{port:?}");
        assert!((port.min_size..=port.max_size).contains(&size), "{port:?}");
        let fixed = port.flags.iter().any(|f| f == "$uneditable");
        assert!(ty != EItemType::WeaponGun || fixed, "{port:?}");
    }

    let (mut read, mut absent) = (0, 0);
    for (guid, v) in w.vehicles().iter() {
        let def = match VehicleDefinition::read(&w.assets, &v.definition, &v.modification) {
            Ok(def) => def,
            // A few AI vehicles name a file the game does not ship.
            Err(Error::FileNotInP4k(_)) => {
                absent += 1;
                continue;
            }
            Err(e) => return Err(format!("{}: {e}", w.name(guid)).into()),
        };
        assert!(!def.parts.is_empty(), "{}: no parts", w.name(guid));
        read += 1;
    }
    assert!(absent * 50 < read, "{absent} files absent, {read} read");
    Ok(format!(
        "the Centaurus matches, {read} vehicles have parts, {absent} without a file"
    ))
}

/// Every clip of every `.dba` is named by the path of a `.caf`, which a wrong
/// table offset breaks for the first clip or for all of them.
fn clip_names(w: &World) -> Outcome {
    let is_dba = |n: &str| n.to_ascii_lowercase().ends_with(".dba");
    let files: Vec<String> = (w.assets.find(is_dba))
        .map(|e| e.name.to_string())
        .collect();
    let mut clips = 0;
    for file in &files {
        for clip in AnimationClips::read(&w.assets, file)?.clips {
            let name = clip.name.to_ascii_lowercase();
            let whole = name.starts_with("animations") && name.ends_with(".caf");
            assert!(whole, "{file}: {:?}", clip.name);
            clips += 1;
        }
    }
    assert!(clips > 10_000, "only {clips} clips");
    Ok(format!("{clips} clips in {} files", files.len()))
}

/// Every record is found again at its path.
fn record_paths(w: &World) -> Outcome {
    let paths = w.paths();
    for r in paths.iter() {
        assert!(paths.at(&r.path).contains(&r.guid), "{}", r.path);
    }
    Ok(format!("{} records", paths.len()))
}

/// Every navigation chunk of a third of the containers ends where its counts say, whichever of its
/// versions it is, and every triangle has corners of its own.
fn navigation(w: &World) -> Outcome {
    let found = w.each_soc("navigation", 3, |soc| {
        let meshes = NavigationMesh::read_all(soc).map_err(|e| e.to_string())?;
        let mut n = [meshes.len(), 0, 0];
        for m in &meshes {
            for t in &m.triangles {
                let [a, b, c] = t.vertices;
                if a.max(b).max(c) as usize >= m.positions.len() {
                    return Err("a corner that is not there".to_string());
                }
                n[1] += 1;
                n[2] += usize::from(a != b && b != c && a != c);
            }
        }
        Ok(n)
    })?;
    let mut sum = [0usize; 3];
    for n in &found {
        (0..3).for_each(|i| sum[i] += n[i]);
    }
    let [meshes, triangles, whole] = sum;
    assert!(meshes > 1_000, "only {meshes} meshes");
    assert_eq!(whole, triangles, "a triangle without three corners");
    Ok(format!("{meshes} meshes, {triangles} triangles"))
}
