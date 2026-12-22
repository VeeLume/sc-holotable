//! Where lootables sit (LIVE 5.0): every object container walked for the
//! entities that place a lootable — corpses by their class, containers by
//! the harvestable slot config a `looseSubConfigBase` names — and each
//! socpak joined to the star-map places it belongs to. Prints the
//! placements by kind, how many reach a place, and the places with the
//! most loot entities. Asserts that at least 100 lootables are placed,
//! cave corpses (`Corpse_Male_Cave`) among them, that the distribution
//! centres' areas get their spawn points, that every centre's layout reaches
//! the centre, that Nyx I's loot is split over its named outposts, and that
//! most container placements reach a place.
//!
//! ```bash
//! cargo run -p sc-loot --release --example placement_probe
//! ```

use std::collections::{BTreeMap, HashMap};

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid, RecordCollection};
use sc_items::Items;
use sc_loot::{LootPlacements, LootTables, Lootables, Placed};
use sc_tags::Tags;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    println!("{} v{}", install.channel, install.short_version());
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let items = Items::build(datacore.records());
    let tags = Tags::build(datacore.records());
    let tables = LootTables::build(&datacore, &items, &tags);
    let lootables = Lootables::build(&datacore, &tables);
    let placements = LootPlacements::cook(&assets, &lootables)?;
    let db = datacore.db();
    let name = |g: &Guid| {
        db.record(g)
            .and_then(|r| {
                r.name()
                    .map(|n| n.split_once('.').map_or(n, |(_, n)| n).to_string())
            })
            .unwrap_or_else(|| g.to_string())
    };
    let mut kinds: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    let mut per_place: HashMap<Guid, usize> = HashMap::new();
    for (_, list) in placements.iter() {
        for p in list {
            let kind = match p.placed {
                Placed::Entity => "entity",
                Placed::Container { .. } => "container",
                Placed::Points { entry: Some(_), .. } => "points (entry)",
                Placed::Points { entry: None, .. } => "points (default)",
            };
            let k = kinds.entry(kind).or_default();
            k.0 += 1;
            k.1 += p.count;
            if !p.places.is_empty() {
                k.2 += 1;
            }
            for (place, n) in &p.places {
                *per_place.entry(*place).or_default() += n * p.count;
            }
        }
    }
    println!(
        "{} of {} lootables placed",
        placements.len(),
        lootables.len()
    );
    for (k, (socpaks, entities, placed)) in &kinds {
        println!(
            "  {k}: {socpaks} socpak placements ({entities} entities), {placed} reach a place"
        );
    }
    let mut top: Vec<(&Guid, &usize)> = per_place.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.to_string().cmp(&b.0.to_string())));
    println!("{} places hold loot; the most:", per_place.len());
    for (place, n) in top.iter().take(12) {
        println!(
            "  {n:>6}  {}  ({} lootables)",
            name(place),
            placements.at(place).len()
        );
    }
    let mut unreached: BTreeMap<String, usize> = BTreeMap::new();
    for (_, list) in placements.iter() {
        for p in list.iter().filter(|p| p.places.is_empty()) {
            let dir: Vec<&str> = p.socpak.split('/').take(5).collect();
            *unreached.entry(dir.join("/")).or_default() += p.count;
        }
    }
    if let Some(want) = std::env::args().skip_while(|a| a != "--socpak").nth(1) {
        for (g, list) in placements.iter() {
            for p in list.iter().filter(|p| p.socpak.contains(want.as_str())) {
                let at: Vec<String> = p
                    .places
                    .iter()
                    .map(|(g, n)| format!("{} x{n}", name(g)))
                    .collect();
                println!("  {} x{} {} -> {at:?}", p.socpak, p.count, name(g));
            }
        }
    }
    if std::env::args().any(|a| a == "--unreached") {
        for (g, list) in placements.iter() {
            for p in list.iter().filter(|p| p.places.is_empty()) {
                println!("  unreached {} x{} {}", p.socpak, p.count, name(g));
            }
        }
    }
    println!("entities in socpaks that reach no place, by directory:");
    for (d, n) in &unreached {
        println!("  {n:>5}  {d}");
    }
    assert!(placements.len() >= 100);
    // LIVE 5.0's rooms list their spawn points in a cooked member; without
    // it the distribution centres' areas have none.
    let mut areas: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (g, list) in placements.iter() {
        if lootables.get(g).is_none_or(|l| l.entries.is_empty()) {
            continue;
        }
        let a = areas.entry(name(g)).or_default();
        for p in list {
            match p.placed {
                Placed::Points { .. } => a.0 += p.count,
                _ => a.1 += p.count,
            }
        }
    }
    println!("slot presets (spawn points, areas without any): {areas:?}");
    let centres = areas
        .iter()
        .filter(|(n, _)| n.starts_with("V3SlotPreset_DistributionCentres"))
        .fold((0, 0), |s, (_, a)| (s.0 + a.0, s.1 + a.1));
    assert!(centres.0 > 5_000 && centres.1 < 30, "{centres:?}");
    // Nyx I's locations are areas of one preset whose points sit in the
    // tiles below them in the map's hierarchy, each under a faction preset.
    let theme = |g: &Guid| {
        let n = name(g);
        n.rsplit_once('_').map_or(n.clone(), |(_, n)| n.to_string())
    };
    let mut by_themes: BTreeMap<Vec<String>, (usize, usize)> = BTreeMap::new();
    for (g, list) in placements.iter() {
        let generic = name(g) == "V3SlotPreset_Loot_Generic_HCD";
        for p in list.iter().filter(|p| generic || !p.themes.is_empty()) {
            let t = by_themes
                .entry(p.themes.iter().map(&theme).collect())
                .or_default();
            match p.placed {
                Placed::Points { .. } => t.0 += p.count,
                _ => t.1 += p.count,
            }
        }
    }
    println!("themes of places (area points, other loot):");
    for (t, n) in &by_themes {
        println!("  {n:?}  {}", t.join(", "));
    }
    let nyx: usize = by_themes.values().map(|n| n.0).sum();
    println!("Nyx I: {nyx} points");
    assert!(nyx > 30_000 && by_themes.len() > 5);
    // The finished layout of a distribution centre is included by an entity
    // that belongs to the centre, which is on the star map.
    let mut centres: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (_, list) in placements.iter() {
        for p in list.iter().filter(|p| p.socpak.contains("/dc_interiors/")) {
            let at = p.places.iter().map(|(g, n)| format!("{} x{n}", name(g)));
            centres.insert(&p.socpak, at.collect());
        }
    }
    println!("distribution centre interiors:");
    for (socpak, at) in &centres {
        println!(
            "  {} -> {at:?}",
            socpak.rsplit('/').next().unwrap_or(socpak)
        );
    }
    let reached = centres.values().filter(|at| !at.is_empty()).count();
    assert!(reached >= 13, "{reached} centres reach a place");
    // Nyx I's outposts are map markers; every loot entity there is in one.
    let text = data.locale.hashes();
    let mut outposts: HashMap<&str, usize> = HashMap::new();
    let (mut marked, mut themed) = (0, 0);
    for (_, list) in placements.iter() {
        for p in list.iter().filter(|p| !p.themes.is_empty()) {
            themed += p.count * p.places.iter().map(|(_, n)| n).sum::<usize>();
            marked += p.markers.iter().map(|(_, n)| n).sum::<usize>();
            for (id, n) in &p.markers {
                *outposts.entry(id).or_default() += n;
            }
        }
    }
    let mut top: Vec<(&str, usize)> = outposts.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let title = |id: &str| placements.marker(id)?.display_name(&text);
    let named = top.iter().filter(|(id, _)| title(id).is_some()).count();
    println!(
        "Nyx I: {marked} of {themed} loot entities in {} locations, {named} with a name; the most:",
        top.len()
    );
    for (id, n) in top.iter().take(12) {
        let at = placements.marker(id).and_then(|m| m.position);
        println!("  {n:>6}  {:?} at {at:.0?}", title(id));
    }
    assert!(marked * 10 > themed * 9 && named > 500);
    let cave = db
        .all_records()
        .find(|r| r.name() == Some("EntityClassDefinition.Corpse_Male_Cave"))
        .map(|r| r.id())
        .ok_or("no Corpse_Male_Cave")?;
    assert!(placements.contains(&cave), "cave corpses are placed");
    let (socpaks, _, placed) = kinds.get("container").copied().unwrap_or_default();
    assert!(
        placed * 2 > socpaks,
        "most container placements reach a place"
    );
    Ok(())
}
