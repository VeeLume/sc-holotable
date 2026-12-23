//! `sc-acquisitions`.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use sc_acquisitions::{Acquisition, Grant, Listing, Source, Status, Unlock};
use sc_crafting::GlobalParams;
use sc_extract::generated::{DataForgeComponentParamsPtr, EItemType};
use sc_extract::{Guid, RecordCollection, Value};
use sc_missions::{Encounter, ShipSlot, TagBag};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("acquisitions::vehicle_listing", vehicle_listing),
    ("acquisitions::stock", stock),
    ("acquisitions::locked_mounts", locked_mounts),
    ("acquisitions::purchasable_marks_nothing", purchasable),
    ("acquisitions::crafting", crafting),
    ("acquisitions::rewards", rewards),
    ("acquisitions::no_loot", no_loot),
    ("acquisitions::ship_spawns", ship_spawns),
];

/// Vehicles by listing and status (LIVE 5.0's counts).
fn vehicle_listing(w: &World) -> Outcome {
    let mut ships: BTreeMap<String, usize> = BTreeMap::new();
    for a in w.acquisitions().values() {
        if let Some(listing) = a.listing {
            let key = format!("{listing:?} {:?}", a.status());
            *ships.entry(key).or_default() += 1;
        }
    }
    let of = |l: Listing, s: Status| ships.get(&format!("{l:?} {s:?}")).copied();
    let counts = [
        of(Listing::Base, Status::Obtainable),
        of(Listing::Edition, Status::Obtainable),
        of(Listing::Reward, Status::Obtainable),
        of(Listing::Variant, Status::Unobtainable),
    ];
    assert_eq!(counts, [218, 25, 58, 817].map(Some), "{ships:?}");
    Ok(format!("{ships:?}"))
}

/// The Centaurus is obtainable and so are its stock CF-557 guns.
fn stock(w: &World) -> Outcome {
    let vehicle = w.entity("RSI_Constellation_Mk5_Centaurus")?;
    assert_eq!(w.acquisitions().status(&vehicle), Status::Obtainable);
    let gun = w.entity("KLWE_LaserRepeater_S5")?;
    let a = w.acquisitions().get(&gun).ok_or("no CF-557")?;
    assert!(a.sources.contains(&Source::Stock { vehicle }));
    Ok("the Centaurus carries its CF-557s".into())
}

/// Sitting only in locked ports proves nothing: the Bengal's Slayer cannon
/// stays unknown, the M4A is obtainable by crafting. A missile in no stock
/// loadout is unknown.
fn locked_mounts(w: &World) -> Outcome {
    for (name, status) in [
        ("Bengal_Turret_BallisticCannon_S8", Status::Unknown),
        ("BEHR_LaserCannon_S2", Status::Obtainable),
    ] {
        let a = w.acquisitions().get(&w.entity(name)?);
        let a = a.ok_or(format!("{name} carried by no stock"))?;
        assert_eq!(a.status(), status, "{name}");
        assert!(a.locked_only(), "{name}");
    }
    let citcon = w.entity("MISL_S02_CS_FSKI_Tempest_CitCon")?;
    assert!(w.acquisitions().get(&citcon).is_none());
    assert_eq!(w.acquisitions().status(&citcon), Status::Unknown);
    Ok("Slayer, M4A, Tempest CitCon".into())
}

/// Every locked-only gun without a source carries `SCItemPurchasableParams`,
/// so it marks no shop item.
fn purchasable(w: &World) -> Outcome {
    let store = w.datacore.records();
    let classes = &store.records.multi_feature.entity_class_definition;
    let marks = |c: &DataForgeComponentParamsPtr| {
        matches!(c, DataForgeComponentParamsPtr::SCItemPurchasableParams(_))
    };
    let mut guns = 0;
    for (guid, item) in w.items().iter() {
        let a = w.acquisitions().get(guid);
        if item.item_type != EItemType::WeaponGun
            || w.acquisitions().status(guid) != Status::Unknown
            || !a.is_some_and(Acquisition::locked_only)
        {
            continue;
        }
        let class = classes.get(guid).and_then(|h| h.get(&store.pools));
        let marked = class.is_some_and(|e| e.components.iter().any(marks));
        assert!(marked, "{} does not carry it", w.name(guid));
        guns += 1;
    }
    assert!(guns > 0, "no locked-only gun without a source");
    Ok(format!("{guns} guns"))
}

/// Every item a starting blueprint makes reads Craft / Default, and mission
/// blueprint pools add more.
fn crafting(w: &World) -> Outcome {
    let params = GlobalParams::build(&w.datacore).ok_or("no CraftingGlobalParams")?;
    let mut defaults = 0;
    for bp in &params.default_blueprint_whitelist {
        // Not every starting blueprint creates an item (dismantling).
        let made = w.blueprints().get(bp).and_then(|b| b.crafted_entity_guid());
        let Some(made) = made else { continue };
        let a = w.acquisitions().get(&made);
        let a = a.ok_or("a starting blueprint's item is unclassified")?;
        let want = Source::Craft {
            blueprint: *bp,
            unlock: Unlock::Default,
        };
        assert!(a.sources.contains(&want), "{}", w.name(&made));
        defaults += 1;
    }
    let sources = w.acquisitions().values().flat_map(|a| &a.sources);
    let by_mission = |s: &&Source| {
        matches!(
            s,
            Source::Craft {
                unlock: Unlock::Missions(_),
                ..
            }
        )
    };
    let missions = sources.filter(by_mission).count();
    assert!(defaults > 0 && missions > 0);
    Ok(format!("{defaults} from the start, {missions} by missions"))
}

/// Every record a reward struct hands out (walked on the raw layer) has a
/// Reward source, but for those only unreferenced award records hold.
fn rewards(w: &World) -> Outcome {
    let db = w.datacore.db();
    let mut handed: HashSet<Guid> = HashSet::new();
    for m in db.data_mappings() {
        let Ok(index) = usize::try_from(m.struct_index) else {
            continue;
        };
        let field = match db.struct_name(index) {
            Some("ContractResult_Item" | "ItemAwardEntityClass") => "entityClass",
            Some("SWeightedRewardEntry") => "rewardEntityRecord",
            _ => continue,
        };
        for i in 0..m.struct_count {
            let value = db.instance(index as u32, i).get(field);
            if let Some(Value::Reference(Some(r))) = value {
                handed.insert(r.guid);
            }
        }
    }
    let reward = |s: &Source| matches!(s, Source::Reward(_));
    let store = w.datacore.records();
    let awards = &store.records.multi_feature.item_award_weightings_record;
    let mut dead = 0;
    for g in &handed {
        let a = w.acquisitions().get(g);
        if a.is_some_and(|a| a.sources.iter().any(reward)) {
            continue;
        }
        let holders = w.graph().incoming(g).iter();
        let holders: Vec<&Guid> = holders.filter(|r| awards.contains_key(r)).collect();
        assert!(
            !holders.is_empty() && holders.iter().all(|r| w.graph().incoming(r).is_empty()),
            "{} is handed out by something not modelled",
            w.name(g)
        );
        dead += 1;
    }
    let sources = || w.acquisitions().values().flat_map(|a| &a.sources);
    let missions = sources().filter(|s| matches!(s, Source::Reward(Grant::Missions(_))));
    let generators = sources().filter(|s| matches!(s, Source::Reward(Grant::Generator(_))));
    let (missions, generators) = (missions.count(), generators.count());
    assert!(missions > 0 && generators > 0);
    Ok(format!(
        "{} handed out, {dead} by unreferenced records",
        handed.len()
    ))
}

/// Ship parts are no loot, but thousands of items are.
fn no_loot(w: &World) -> Outcome {
    let loot = |a: &Acquisition| a.sources.iter().any(|s| matches!(s, Source::Loot { .. }));
    for name in [
        "Bengal_Turret_BallisticCannon_S8",
        "POWR_S02_IASI_NameA_SCItem",
    ] {
        let a = w.acquisitions().get(&w.entity(name)?);
        assert!(!a.is_some_and(loot), "{name} drops as loot");
    }
    let items = w.acquisitions().values().filter(|a| loot(a)).count();
    assert!(items > 1_000, "{items} items drop");
    Ok(format!("{items} items drop"))
}

/// `ShipSpawns` and `Source::NpcSpawn` agree with a walk over every
/// mission's ship slots.
fn ship_spawns(w: &World) -> Outcome {
    let mut slots: Vec<&ShipSlot> = Vec::new();
    for e in w.missions().contracts.iter().flat_map(|m| &m.encounters) {
        if let Encounter::Ships(s) = e {
            let groups = s.phases.iter().flat_map(|p| &p.groups);
            slots.extend(groups.flat_map(|g| &g.options));
        }
    }
    let flag: Guid = TagBag::ITEM_PORTS_UNLOCKED.parse()?;
    assert_eq!(
        w.tags().path(&flag),
        ["AI", "Ship", "SpawnFlags", "ItemPortsUnlocked"]
    );
    let vehicles_of = |unlocked_only: bool| -> BTreeSet<String> {
        (slots.iter())
            .filter(|s| !unlocked_only || s.positive.iter().any(|(g, _)| *g == flag))
            .flat_map(|s| s.candidates.iter().map(|c| c.entity_guid))
            .filter(|g| w.vehicles().contains(g))
            .map(|g| g.to_string())
            .collect()
    };
    let spawns = w.ship_spawns();
    let listed = |unlocked_only: bool| -> BTreeSet<String> {
        (spawns.iter())
            .filter(|(_, s)| !unlocked_only || s.iter().any(|s| s.ports_unlocked))
            .map(|(g, _)| g.to_string())
            .collect()
    };
    assert_eq!(listed(false), vehicles_of(false));
    assert_eq!(listed(true), vehicles_of(true));
    let mut parts = 0;
    for (item, a) in w.acquisitions().iter() {
        let changeable = |v: &Guid, editable: bool| editable && spawns.contains(v);
        let mounted = a.mounts.iter().any(|m| changeable(&m.vehicle, m.editable));
        let want = mounted && !w.vehicles().contains(item);
        let spawned = |s: &Source| matches!(s, Source::NpcSpawn { .. });
        assert_eq!(a.sources.iter().any(spawned), want, "{}", w.name(item));
        parts += usize::from(want);
    }
    Ok(format!("{} vehicles, {parts} parts", spawns.len()))
}
