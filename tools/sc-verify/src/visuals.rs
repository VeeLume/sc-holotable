//! `sc-items-visuals`.

use std::collections::{BTreeMap, BTreeSet};

use sc_extract::{AssetIndex, AssetSource, CharacterDefinition, Guid, MeshGeometry};
use sc_items_visuals::{Attached, Body, GeometryNode, Palettes, Part, RecordCollection, Visual};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("visuals::headgear_tags", headgear_tags),
    ("visuals::hair_under_a_helmet", hair_under_a_helmet),
    ("visuals::asset_index", asset_index),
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
