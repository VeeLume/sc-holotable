//! `sc-items-visuals`.

use std::collections::{BTreeMap, BTreeSet};

use sc_extract::generated::EItemType;
use sc_extract::{AssetIndex, AssetSource, CharacterDefinition, Guid, Material, MeshGeometry};
use sc_items_visuals::{Attached, Body, GeometryNode, Palettes, Part, RecordCollection, Visual};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("visuals::headgear_tags", headgear_tags),
    ("visuals::hair_under_a_helmet", hair_under_a_helmet),
    ("visuals::asset_index", asset_index),
    ("visuals::material_palettes", material_palettes),
    ("visuals::gun_parts", gun_parts),
];

/// Every tag headgear asks for picks a variant of some hair or beard.
fn headgear_tags(w: &World) -> Outcome {
    fn variants<'a>(node: &'a GeometryNode, out: &mut BTreeSet<&'a str>) {
        out.insert(&node.tags);
        node.variants.iter().for_each(|v| variants(v, out));
    }
    let mut known = BTreeSet::new();
    let mut asked: BTreeMap<&str, usize> = BTreeMap::new();
    for v in w.visuals().values() {
        if let Some(node) = &v.geometry {
            variants(node, &mut known);
        }
        for tag in v.headwear.iter().flat_map(|h| h.tags()) {
            *asked.entry(tag).or_default() += 1;
        }
    }
    for tag in asked.keys() {
        assert!(known.contains(tag), "nothing has a {tag} variant");
    }
    assert!(asked.len() >= 3, "{asked:?}");
    Ok(format!("{asked:?}"))
}

/// A bare head keeps its hair and beard; under a helmet on the same body
/// they are the cap and the short beard.
fn hair_under_a_helmet(w: &World) -> Outcome {
    let visuals = w.visuals();
    let with = |ports: [&str; 2]| -> Result<Guid, String> {
        let fits = |v: &Visual| {
            v.look(&["Male"]).is_some()
                && ports.iter().all(|p| v.port(p).is_some_and(|p| p.skinned))
        };
        let mut found: Vec<_> = visuals.iter().filter(|(_, v)| fits(v)).collect();
        found.sort_by_key(|(g, _)| w.name(g));
        let first = found.first().map(|(g, _)| **g);
        first.ok_or_else(|| format!("nothing has {ports:?}"))
    };
    let on = |port: &str, item, children| Attached {
        port: port.into(),
        item,
        children: Some(children),
    };
    let (hair, beard) = (w.entity("hair_13")?, w.entity("facial_hair_052")?);
    let body = with(["Head_ItemPort", "Armor_Helmet"])?;
    let head = with(["Hair_ItemPort", "Beard_ItemPort"])?;
    let mut helmets: Vec<_> = (visuals.iter())
        .filter(|(_, v)| (v.headwear.iter()).any(|h| h.tags().count() == 2))
        .map(|(g, _)| (w.name(g), *g))
        .collect();
    helmets.sort_by(|a, b| a.0.cmp(&b.0));
    let (helmet_name, helmet) = helmets.first().ok_or("no helmet")?;

    let palettes = Palettes::build(&w.datacore);
    let drawn = |helmet: Option<Guid>| -> Result<[String; 2], String> {
        let face = vec![
            on("Hair_ItemPort", hair, vec![]),
            on("Beard_ItemPort", beard, vec![]),
        ];
        let mut worn = vec![on("Head_ItemPort", head, face)];
        worn.extend(helmet.map(|h| on("Armor_Helmet", h, vec![])));
        let scene = visuals
            .scene(&palettes, &body, Some(&worn), Body::Male, |path| {
                CharacterDefinition::read(&w.assets, path).map_err(|e| e.to_string())
            })
            .ok_or("the body has no geometry")?;
        let find = |item: Guid| {
            let part = part(&scene.root, &item)?;
            Some(part.pieces.first()?.geometry.to_ascii_lowercase())
        };
        match (find(hair), find(beard)) {
            (Some(h), Some(b)) => Ok([h, b]),
            other => Err(format!("{other:?} with notes {:?}", scene.notes)),
        }
    };
    let [bare_hair, bare_beard] = drawn(None)?;
    assert!(bare_hair.ends_with("m_hair_13.skin"), "{bare_hair}");
    assert!(bare_beard.ends_with("m_facial_hair_052.skin"));
    let [cap, short] = drawn(Some(*helmet))?;
    assert!(cap.ends_with("m_rsi_snoopy_cap_01.skin"), "{cap}");
    assert!(short.ends_with("m_facial_hair_011.skin"), "{short}");
    Ok(format!("{} under {helmet_name}", w.name(&body)))
}

fn part<'a>(at: &'a Part, item: &Guid) -> Option<&'a Part> {
    if at.item.as_ref() == Some(item) {
        return Some(at);
    }
    at.attachments.iter().find_map(|a| part(&a.part, item))
}

/// A ship gun's own parts (barrel, mechanism, power array, ventilation) each
/// sit on a helper that is a node of the gun's file.
fn gun_parts(w: &World) -> Outcome {
    let visuals = w.visuals();
    let is_gun = |g: &Guid| (w.items().get(g)).is_some_and(|i| i.item_type == EItemType::WeaponGun);
    let (mut guns, mut parts) = (0, 0);
    let mut missing = BTreeSet::new();
    let mut files: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (guid, gun) in visuals.iter().filter(|(g, _)| is_gun(g)) {
        let Some(look) = gun.look(&[]) else { continue };
        let drawn: Vec<_> = (gun.default_loadout.iter())
            .filter(|e| e.item.is_some_and(|i| visuals.contains(&i)))
            .collect();
        if drawn.is_empty() {
            continue;
        }
        guns += 1;
        let path = look.geometry.to_ascii_lowercase();
        if !files.contains_key(&path) {
            let mesh = MeshGeometry::read_shape_level(&w.assets, &path, 2)?;
            let names = mesh.nodes.iter().map(|n| n.name.to_ascii_lowercase());
            files.insert(path.clone(), names.collect());
        }
        for entry in drawn {
            let helper = gun.port(&entry.port).and_then(|p| p.helper.as_deref());
            match helper {
                Some(h) if files[&path].contains(&h.to_ascii_lowercase()) => parts += 1,
                _ => {
                    missing.insert(format!("{} {}: {helper:?}", w.name(guid), entry.port));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
    assert!(parts > 200, "only {parts} parts");
    Ok(format!("{parts} parts on {guns} guns"))
}

/// Items whose record names no palette take their material's, by the path the
/// `.mtl` writes: a turret its ship's, a radar that of the shared material.
fn material_palettes(w: &World) -> Outcome {
    let palettes = Palettes::build(&w.datacore);
    let at = |path: &str| palettes.by_path(path).ok_or(format!("no palette {path}"));
    let tints = |path: &str| at(path).map(|p| p.entries.map(|e| e.tint));
    assert_eq!(tints("default")?, [[255; 3], [112; 3], [21; 3]]);
    let [a, b, c] = tints("Generic/gen_cyan_grey_darkgrey_a")?;
    assert_eq!(tints("gen_cyan_grey_darkgrey_a<321>")?, [c, b, a]);
    for child in [
        "Brand/Colonialism/col_default|accent_b",
        "Brand/DistributionCentres/dc_default|ext_maintenance",
    ] {
        at(child)?;
    }

    let material = |piece: &sc_items_visuals::Piece| match &piece.material {
        Some(path) => Material::read(&w.assets, path).ok(),
        None => Material::of_geometry(&w.assets, &piece.geometry).ok()?,
    };
    for (item, palette) in [
        ("MRCK_S05_ANVL_Gladiator_Quad_S05", "anvl_gladiator_default"),
        ("RADR_CHCO_S00_FullSpecGo", "gen_glossy_dark_a"),
    ] {
        let scene = w
            .visuals()
            .scene(&palettes, &w.entity(item)?, None, Body::Male, |path| {
                CharacterDefinition::read(&w.assets, path).map_err(|e| e.to_string())
            });
        let mut scene = scene.ok_or(format!("{item} has no geometry"))?;
        assert_eq!(scene.root.palette, None, "{item}");
        scene.fill_palettes(&palettes, material);
        assert_eq!(scene.root.palette, palettes.by_path(palette), "{item}");
    }

    let unnamed: BTreeSet<_> = (w.visuals().values())
        .filter_map(|v| v.look(&[]))
        .filter(|l| l.palette.is_none() && !l.geometry.to_ascii_lowercase().ends_with(".chr"))
        .map(|l| (l.geometry, l.material))
        .collect();
    let (mut read, mut named, mut gone, mut tinted) = (0, 0, BTreeSet::new(), 0);
    for (geometry, own) in unnamed.iter().step_by(unnamed.len().div_ceil(1000)) {
        let (geometry, own) = (geometry.clone(), own.clone());
        let piece = sc_items_visuals::Piece {
            geometry,
            material: own,
        };
        let Some(m) = material(&piece) else { continue };
        read += 1;
        let layers = m.submaterials.iter().flat_map(|s| &s.layers);
        tinted += usize::from(layers.map(|l| l.palette_tint).any(|t| t > 0));
        let Some(path) = m.default_palette else {
            continue;
        };
        named += 1;
        if palettes.by_path(&path).is_none() {
            gone.insert(path);
        }
    }
    assert!(tinted > 100, "{tinted} tinted");
    assert!(
        gone.len() * 10 < named,
        "{} of {named}: {gone:?}",
        gone.len()
    );
    Ok(format!(
        "of {read} models without a palette {tinted} are tinted, {named} name one in the material, {} of them gone",
        gone.len()
    ))
}

/// Files read through a cooked asset index are byte for byte those a full
/// open reads, and the archive's file list stays unloaded until a path is
/// asked for that the index does not list.
fn asset_index(w: &World) -> Outcome {
    const HOST_FILES: [&str; 2] = [
        "localization/english/global.ini",
        "ui/fonts/shared/fonts_en.gfx",
    ];
    let mut builder = AssetIndex::builder(&w.assets)?;
    w.visuals().add_files(&mut builder);
    HOST_FILES.iter().for_each(|f| builder.add(f));
    let index = builder.finish();
    let dir = std::env::temp_dir().join(format!("sc-verify-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("assets.index");
    std::fs::write(&file, index.to_bytes())?;
    let p4k = sc_discovery::discover_primary()?.data_p4k();
    let indexed = AssetSource::open_indexed(&p4k, &file)?;

    let models: BTreeSet<&String> = (w.visuals().values())
        .filter_map(|v| v.geometry.as_ref()?.geometry.as_ref())
        .filter(|p| !p.to_ascii_lowercase().ends_with(".cdf"))
        .collect();
    let sample: Vec<_> = (models.iter())
        .step_by(models.len().div_ceil(400))
        .collect();
    let size = |g: MeshGeometry| (g.level, g.positions.len(), g.indices.len());
    let mesh = |from: &AssetSource, path: &str| {
        MeshGeometry::read_shape_level(from, path, 2).ok().map(size)
    };
    for path in &sample {
        let same = indexed.read_data(path).ok() == w.assets.read_data(path).ok();
        assert!(same, "{path}: other bytes");
        assert_eq!(mesh(&indexed, path), mesh(&w.assets, path), "{path}");
    }
    for path in HOST_FILES {
        let same = indexed.read_data(path)? == w.assets.read_data(path)?;
        assert!(same, "{path}: other bytes");
    }
    assert!(!indexed.holds_file_list(), "a listed file opened it all");
    assert!(indexed.try_read("nothing/listed/here.bin")?.is_none());
    assert!(indexed.holds_file_list());
    drop(indexed);
    std::fs::remove_dir_all(&dir)?;
    Ok(format!(
        "{} paths listed, {} of {} models alike",
        index.len(),
        sample.len(),
        models.len()
    ))
}
