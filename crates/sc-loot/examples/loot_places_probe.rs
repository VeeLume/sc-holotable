//! Where loot sits below the planet, and what it sits in (LIVE 5.0).
//!
//! Prints the kind of place each loot entity reaches; for those that only
//! reach a planet or moon, how far the nearest named outpost is
//! (`LootPlacement::near`); and the loot holders by kind (`Holders`).
//! Asserts that every near place is an outpost with a display name on that
//! body, that the near entries never exceed what the body holds, and that
//! a few known holders read right.
//!
//! ```bash
//! cargo run -p sc-loot --release --example loot_places_probe
//! ```

use std::collections::{BTreeMap, HashMap};

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid, RecordCollection};
use sc_items::Items;
use sc_locations::{LocationKind, Locations};
use sc_loot::{
    ContainerKind, Holder, HolderKind, HolderSize, Holders, LootPlacements, LootTables, Lootables,
    NEAR_RANGE,
};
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
    let star_map = Locations::build(datacore.records());
    let placements = LootPlacements::cook(&assets, &lootables)?;

    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut unplaced, mut on_body) = (0, 0);
    let mut near: BTreeMap<&str, usize> = BTreeMap::new();
    let mut outposts: HashMap<Guid, usize> = HashMap::new();
    for p in placements.values().flatten() {
        if p.places.is_empty() {
            unplaced += p.count;
        }
        for (place, n) in &p.places {
            let kind = star_map.kind(place);
            *kinds
                .entry(kind.map_or("?", LocationKind::as_dcb_str))
                .or_default() += n * p.count;
            if matches!(kind, Some(LocationKind::Planet | LocationKind::Moon)) {
                on_body += n * p.count;
                let here: usize = p
                    .near
                    .iter()
                    .filter(|x| x.body == *place)
                    .map(|x| x.count)
                    .sum();
                assert!(here <= n * p.count);
            }
        }
        assert!(p.near.is_sorted_by(|a, b| a.distance <= b.distance));
        for x in &p.near {
            assert!(x.distance <= NEAR_RANGE);
            let place = star_map.get(&x.place).ok_or("near place unknown")?;
            assert!(matches!(
                place.kind,
                LocationKind::Outpost
                    | LocationKind::OutpostInvalidQt
                    | LocationKind::PointOfInterest
            ));
            assert!(place.display_name(&data.locale).is_some());
            let bin = match x.distance {
                d if d <= 600.0 => "a) within 600 m",
                d if d <= 2_000.0 => "b) within 2 km",
                _ => "c) within 10 km",
            };
            *near.entry(bin).or_default() += x.count;
            *outposts.entry(x.place).or_default() += x.count;
        }
    }
    println!("loot entities by the place they reach: {kinds:?}; none {unplaced}");
    println!(
        "{on_body} on a planet or moon, near one of {} named places: {near:?}",
        outposts.len()
    );
    let mut top: Vec<_> = outposts.iter().collect();
    top.sort_by_key(|(g, n)| (std::cmp::Reverse(**n), g.to_string()));
    for (g, n) in top.iter().take(8) {
        let name = star_map.get(g).and_then(|l| l.display_name(&data.locale));
        println!("  {n:>4} {}", name.unwrap_or("?"));
    }

    let holders = Holders::build(&datacore, &items, &tags, &lootables);
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for h in holders.values() {
        *by_kind.entry(format!("{h:?}")).or_default() += 1;
    }
    println!("{} holders:", holders.len());
    for (k, n) in &by_kind {
        println!("  {n:>4} {k}");
    }
    let of = |name: &str| {
        let full = format!("EntityClassDefinition.{name}");
        datacore
            .db()
            .all_records()
            .find(|r| r.name() == Some(full.as_str()))
            .and_then(|r| holders.get(&r.id()).copied())
    };
    let container = |kind, size| {
        Some(Holder {
            kind: HolderKind::Container(kind),
            size,
        })
    };
    assert_eq!(
        of("Lootable_Generated_Container_03"),
        container(ContainerKind::Military, Some(HolderSize::Medium))
    );
    assert_eq!(
        of("Lootable_Container_Small"),
        container(ContainerKind::Unspecified, Some(HolderSize::Small))
    );
    let kind = |n| of(n).map(|h| h.kind);
    assert_eq!(
        kind("Lootable_Generated_Container_02"),
        Some(HolderKind::Container(ContainerKind::Medical))
    );
    assert_eq!(kind("Corpse_Male_Cave"), Some(HolderKind::Corpse));
    assert_eq!(
        kind("Weapon_Rack_1_Volt_Rifle_Common_001"),
        Some(HolderKind::Usable)
    );
    assert!(holders.values().all(|h| h.kind != HolderKind::Other));
    Ok(())
}
