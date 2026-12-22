//! What the data says about taking parts off ships that missions spawn:
//! how many mission ship candidates carry a stock loadout, which of their
//! parts sit in ports a player can change, which slots carry which
//! spawn-state tag, and how wide the candidate pools are.
//!
//! ```bash
//! cargo run -p sc-acquisitions --release --example npc_ship_sources_probe
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use sc_acquisitions::{Acquisitions, RecordCollection, ShipSpawns, Source};
use sc_crafting::Blueprints;
use sc_extract::generated::EItemType;
use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid};
use sc_items::Items;
use sc_loot::{LootTables, Lootables};
use sc_missions::{Encounter, Missions, ShipSlot};
use sc_tags::Tags;
use sc_vehicles::{PortContainers, Vehicles};

const KINDS: [(&str, EItemType); 6] = [
    ("shield", EItemType::Shield),
    ("power plant", EItemType::PowerPlant),
    ("cooler", EItemType::Cooler),
    ("quantum drive", EItemType::QuantumDrive),
    ("gun", EItemType::WeaponGun),
    ("radar", EItemType::Radar),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    println!("{} v{}", install.channel, install.short_version());
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let items = Items::build(datacore.records());
    let tags = Tags::build(datacore.records());
    let containers = PortContainers::build(&datacore, &assets);
    let vehicles = Vehicles::build(&datacore, &items, &containers, &assets);
    let blueprints = Blueprints::build(&datacore, &items);
    let missions = Missions::build(&datacore);
    let tables = LootTables::build(&datacore, &items, &tags);
    let lootables = Lootables::build(&datacore, &tables);
    let spawns = ShipSpawns::build(&missions, &vehicles);
    let acq = Acquisitions::build(
        &datacore,
        &vehicles,
        &containers,
        &blueprints,
        &missions,
        &spawns,
        &tables,
        &lootables,
    );

    // Every ship slot with its mission.
    let mut slots: Vec<(Guid, &ShipSlot)> = Vec::new();
    let mut multi = 0usize;
    let mut uneven = 0usize;
    for m in &missions.contracts {
        for e in &m.encounters {
            let Encounter::Ships(s) = e else { continue };
            for g in s.phases.iter().flat_map(|p| &p.groups) {
                multi += usize::from(g.options.len() > 1);
                uneven += usize::from(g.options.len() > 1 && !g.weight_uniform);
                slots.extend(g.options.iter().map(|o| (m.id, o)));
            }
        }
    }
    let with_ships: HashSet<Guid> = slots.iter().map(|(m, _)| *m).collect();
    println!(
        "{} missions, {} with ship slots, {} slots; {multi} pick-one groups, {uneven} with uneven weights; {} slots merge location tags",
        missions.contracts.len(),
        with_ships.len(),
        slots.len(),
        slots
            .iter()
            .filter(|(_, s)| s.include_location_ai_spawn_tags)
            .count()
    );

    let all: HashSet<Guid> = slots
        .iter()
        .flat_map(|(_, s)| s.candidates.iter().map(|c| c.entity_guid))
        .collect();
    let ships: HashSet<Guid> = all
        .iter()
        .filter(|g| vehicles.contains(g))
        .copied()
        .collect();
    println!(
        "{} distinct candidates, {} are vehicles, {} are not",
        all.len(),
        ships.len(),
        all.len() - ships.len()
    );

    // Mounts by vehicle, from the existing evidence.
    let mut mounts: HashMap<Guid, Vec<(Guid, bool)>> = HashMap::new();
    for (item, a) in acq.iter() {
        for m in a.mounts.iter().filter(|m| ships.contains(&m.vehicle)) {
            mounts
                .entry(m.vehicle)
                .or_default()
                .push((*item, m.editable));
        }
    }
    println!("{} candidate vehicles have a stock loadout", mounts.len());
    for (label, kind) in &KINDS {
        // (ships with a port for it, ships carrying it, in a port players can change)
        let ported = ships
            .iter()
            .filter(|g| {
                vehicles.get(g).is_some_and(|v| {
                    v.ports
                        .iter()
                        .any(|p| p.types.iter().any(|t| t.item_type == *kind))
                })
            })
            .count();
        let has = |editable_only: bool| {
            mounts
                .values()
                .filter(|l| {
                    l.iter().any(|(i, e)| {
                        (*e || !editable_only) && items.get(i).is_some_and(|i| i.item_type == *kind)
                    })
                })
                .count()
        };
        println!(
            "  {label:<14} hull port {ported:>4}  carried {:>4}  in a changeable port {:>4}",
            has(false),
            has(true)
        );
    }
    let core = [
        EItemType::Shield,
        EItemType::PowerPlant,
        EItemType::Cooler,
        EItemType::QuantumDrive,
    ];
    let complete: HashSet<Guid> = mounts
        .iter()
        .filter(|(_, l)| {
            core.iter().all(|k| {
                l.iter()
                    .any(|(i, _)| items.get(i).is_some_and(|i| i.item_type == *k))
            })
        })
        .map(|(g, _)| *g)
        .collect();
    println!(
        "  {} carry all of shield, power plant, cooler and quantum drive",
        complete.len()
    );

    // Spawn-state tags by slot and mission.
    let flags = missions.ships.spawn_state_tags();
    let mut by_flag: BTreeMap<String, (usize, HashSet<Guid>, usize, HashSet<Guid>)> =
        BTreeMap::new();
    for (mission, slot) in &slots {
        for (g, _) in slot.positive.iter().filter(|(g, _)| flags.contains(g)) {
            let e = by_flag.entry(tags.path(g).join(" > ")).or_default();
            e.0 += 1;
            e.1.insert(*mission);
            e.2 += usize::from(!slot.candidates.is_empty());
            e.3.extend(
                slot.candidates
                    .iter()
                    .map(|c| c.entity_guid)
                    .filter(|c| ships.contains(c)),
            );
        }
    }
    println!("spawn-state tags: slots / missions / slots with candidates / distinct ships");
    for (path, (n, m, c, s)) in &by_flag {
        println!("  {n:>6} {:>5} {c:>6} {:>4}  {path}", m.len(), s.len());
    }

    // Pool widths (vehicles only), one row per distinct pool.
    let pools: BTreeSet<Vec<String>> = slots
        .iter()
        .map(|(_, s)| {
            let mut v: Vec<String> = s
                .candidates
                .iter()
                .filter(|c| ships.contains(&c.entity_guid))
                .map(|c| c.entity_guid.to_string())
                .collect();
            v.sort();
            v
        })
        .collect();
    let count = |lo: usize, hi: usize| {
        pools
            .iter()
            .filter(|p| (lo..=hi).contains(&p.len()))
            .count()
    };
    println!(
        "{} distinct pools: empty {}, 1 ship {}, 2-5 {}, 6-20 {}, 21-100 {}, over 100 {}",
        pools.len(),
        count(0, 0),
        count(1, 1),
        count(2, 5),
        count(6, 20),
        count(21, 100),
        count(101, usize::MAX)
    );

    // What NpcSpawn sources would add, for all slots and for the slots whose
    // tags say the item ports are unlocked.
    let unlocked = |s: &ShipSlot| {
        s.positive
            .iter()
            .any(|(g, n)| flags.contains(g) && n == "ItemPortsUnlocked")
    };
    for (label, only_unlocked) in [("every slot", false), ("ItemPortsUnlocked slots", true)] {
        let spawned: HashSet<Guid> = slots
            .iter()
            .filter(|(_, s)| !only_unlocked || unlocked(s))
            .flat_map(|(_, s)| s.candidates.iter().map(|c| c.entity_guid))
            .filter(|g| ships.contains(g))
            .collect();
        let missions_n: HashSet<Guid> = slots
            .iter()
            .filter(|(_, s)| (!only_unlocked || unlocked(s)) && !s.candidates.is_empty())
            .map(|(m, _)| *m)
            .collect();
        let mut parts: HashSet<Guid> = HashSet::new();
        for g in &spawned {
            parts.extend(
                mounts
                    .get(g)
                    .into_iter()
                    .flatten()
                    .filter(|(_, e)| *e)
                    .map(|(i, _)| *i),
            );
        }
        println!(
            "{label}: {} missions, {} ships, {} distinct parts in changeable ports",
            missions_n.len(),
            spawned.len(),
            parts.len()
        );
        for (kind_label, kind) in &KINDS {
            let of: Vec<&Guid> = parts
                .iter()
                .filter(|i| items.get(i).is_some_and(|i| i.item_type == *kind))
                .collect();
            let new = of
                .iter()
                .filter(|i| {
                    acq.get(i).is_some_and(|a| {
                        a.sources
                            .iter()
                            .all(|s| matches!(s, Source::NpcSpawn { .. }))
                    })
                })
                .count();
            println!(
                "  {kind_label:<14} {:>4} parts, {new:>3} with no other source",
                of.len()
            );
        }
    }

    // ShipSpawns and Source::NpcSpawn agree with the walk above.
    let flag: Guid = sc_missions::TagBag::ITEM_PORTS_UNLOCKED.parse()?;
    assert_eq!(
        tags.path(&flag),
        ["AI", "Ship", "SpawnFlags", "ItemPortsUnlocked"]
    );
    assert_eq!(spawns.guids().copied().collect::<HashSet<_>>(), ships);
    let tagged = |unlocked_only: bool| -> HashSet<Guid> {
        spawns
            .iter()
            .filter(|(_, s)| !unlocked_only || s.iter().any(|s| s.ports_unlocked))
            .map(|(g, _)| *g)
            .collect()
    };
    let walked: HashSet<Guid> = slots
        .iter()
        .filter(|(_, s)| unlocked(s))
        .flat_map(|(_, s)| s.candidates.iter().map(|c| c.entity_guid))
        .filter(|g| ships.contains(g))
        .collect();
    assert_eq!(tagged(true), walked);
    let sourced: HashSet<Guid> = acq
        .iter()
        .filter(|(_, a)| {
            a.sources
                .iter()
                .any(|s| matches!(s, Source::NpcSpawn { .. }))
        })
        .map(|(g, _)| *g)
        .collect();
    let expected: HashSet<Guid> = mounts
        .values()
        .flatten()
        .filter(|(i, e)| *e && !vehicles.contains(i))
        .map(|(i, _)| *i)
        .collect();
    assert_eq!(sourced, expected);
    let entries: usize = spawns.values().map(Vec::len).sum();
    println!(
        "ShipSpawns: {} vehicles, {entries} slot entries; {} items with an NpcSpawn source",
        spawns.len(),
        sourced.len()
    );
    Ok(())
}
