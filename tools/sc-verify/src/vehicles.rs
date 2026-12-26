//! `sc-vehicles`.

use std::collections::BTreeSet;

use sc_extract::generated::EItemType;
use sc_extract::{Guid, RecordCollection, Value};
use sc_vehicles::{Listing, Loadout, Mounted, Port, Vehicle, fits, is_editable};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("vehicles::centaurus", centaurus),
    ("vehicles::listing", listing),
    ("vehicles::vital_parts", vital_parts),
    ("vehicles::same_ships", same_ships),
    ("vehicles::stock_fits", stock_fits),
    ("vehicles::salvage_slots", salvage_slots),
    ("vehicles::salvage_heads_are_not_insured", salvage_heads),
    ("vehicles::slots_below_locked_ones", slots_below),
];

/// The vehicles a player can own.
fn offered(w: &World) -> impl Iterator<Item = (&Guid, &Vehicle)> {
    (w.vehicles().iter()).filter(|(_, v)| v.listing != Listing::Variant)
}

fn vehicle<'a>(w: &'a World, name: &str) -> Result<&'a Vehicle, String> {
    let guid = w.entity(name)?;
    (w.vehicles().get(&guid)).ok_or_else(|| format!("{name} is no vehicle"))
}

/// A port of a stock loadout.
struct Slot<'a> {
    path: String,
    port: &'a Port,
    item: Option<Guid>,
    /// Whether the player can change it.
    open: bool,
    /// Whether what it holds fits; `None` for an empty port.
    fits: Option<bool>,
}

impl Slot<'_> {
    fn holds(&self, w: &World, kind: EItemType) -> bool {
        let item = self.item.and_then(|i| w.items().get(&i));
        item.is_some_and(|i| i.item_type == kind)
    }
}

/// Every port of a vehicle's stock loadout, those of docked vehicles too.
fn slots<'a>(w: &'a World, guid: &Guid) -> Vec<Slot<'a>> {
    let (vehicles, containers) = (w.vehicles(), w.port_containers());
    let (Some(v), Some(loadout)) = (vehicles.get(guid), Loadout::stock(vehicles, guid)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack: Vec<(&Mounted, Vec<&str>)> =
        loadout.mounted.iter().map(|m| (m, Vec::new())).collect();
    while let Some((m, mut path)) = stack.pop() {
        path.push(&m.port);
        if let Some((chain, holders)) = loadout.chain(&path, vehicles, containers) {
            let port = chain[chain.len() - 1];
            let offered = v.offered_tags(w.items(), &chain, &holders);
            let item = m.item.and_then(|i| w.items().get(&i));
            out.push(Slot {
                path: path.join("/"),
                port,
                item: m.item,
                open: is_editable(&chain),
                fits: item.map(|i| fits(port, i, &offered).is_ok()),
            });
        }
        stack.extend(m.children.iter().map(|c| (c, path.clone())));
    }
    out
}

/// The Constellation Mk V Centaurus as spviewer lists it: its stock parts,
/// its locks, its hull.
fn centaurus(w: &World) -> Outcome {
    let guid = w.entity("RSI_Constellation_Mk5_Centaurus")?;
    let ship = vehicle(w, "RSI_Constellation_Mk5_Centaurus")?;
    assert_eq!(ship.hull_health(), 170_500.0);
    assert_eq!(ship.crew_size, 4);
    let insurance = ship.insurance.as_ref().ok_or("no insurance")?;
    let terms = (insurance.base_wait_minutes, insurance.expediting_fee);
    assert_eq!(terms, (13.5, 6750));
    // erkul's 25.4k is the largest axis.
    assert_eq!(ship.cross_section, Some([8350.0, 11320.0, 25430.0]));

    let slots = slots(w, &guid);
    let at = |path: &str| -> Result<&Slot, String> {
        let slot = slots.iter().find(|s| s.path.eq_ignore_ascii_case(path));
        slot.ok_or_else(|| format!("no port {path}"))
    };
    let parts = [
        ("hardpoint_gun_s5_front_left", "Mount_Gimbal_S5"),
        (
            "hardpoint_gun_s5_front_left/hardpoint_class_2",
            "KLWE_LaserRepeater_S5",
        ),
        ("hardpoint_shield_generator_01", "SHLD_BEHR_S03_5CA_SCItem"),
        ("hardpoint_power_plant_02", "POWR_JUST_S02_Sedulity_SCItem"),
        ("hardpoint_cooler_01", "COOL_JUST_S02_Snowfall_SCItem"),
        ("hardpoint_quantum_drive", "QDRV_RSI_S02_Khaos_SCItem"),
        (
            "hardpoint_quantum_drive/hardpoint_Jump_Drive",
            "JDRV_TARS_S02_Excelsior_SCItem",
        ),
        ("hardpoint_radar", "RADR_WLOP_S03_Lephari"),
        ("hardpoint_life_support", "LFSP_TYDT_S02_ComfortAirPlus"),
        (
            "hardpoint_controller_flight",
            "Controller_Flight_RSI_Constellation_Mk5",
        ),
    ];
    for (path, want) in parts {
        let item = at(path)?.item.ok_or_else(|| format!("{path} is empty"))?;
        assert_eq!(w.name(&item), want, "{path}");
    }
    let count = |below: &str, item: &str| {
        let holds = |s: &&Slot| s.item.is_some_and(|i| w.name(&i) == item);
        let inside = slots.iter().filter(|s| s.path.starts_with(below));
        inside.filter(holds).count()
    };
    assert_eq!(count("hardpoint_turret_upper/", "KLWE_LaserRepeater_S3"), 4);
    let missiles = count("hardpoint_missiles_left/", "MISL_S02_CS_THCN_StrikeForce");
    assert_eq!(missiles, 16);

    // A gimbal stays and its gun can be swapped; thrusters stay, and life
    // support, which lists no types though it says `editable`.
    assert!(!at("hardpoint_gun_s5_front_left")?.open);
    assert!(at("hardpoint_gun_s5_front_left/hardpoint_class_2")?.open);
    assert!(!at("hardpoint_life_support")?.open);
    let mut thrusters = (slots.iter()).filter(|s| s.path.starts_with("hardpoint_thruster_main"));
    assert!(thrusters.all(|s| !s.open));
    Ok(format!("{} ports", slots.len()))
}

/// Every vehicle a player can own has a maker that exists, a career, a role
/// and a description, and NPC craft are not among them.
fn listing(w: &World) -> Outcome {
    let mut counts = [0; 3];
    for (g, v) in offered(w) {
        let name = w.name(g);
        let maker = v.manufacturer.and_then(|m| w.datacore.db().record(&m));
        let known = maker.is_some_and(|m| m.type_name() == Some("SCItemManufacturer"));
        assert!(known, "{name} has no manufacturer");
        let texts = [&v.career_key, &v.role_key, &v.description_key, &v.name_key];
        assert!(texts.iter().all(|t| t.is_some()), "{name} lacks a text");
        assert!(!name.contains("_AI"), "{name} is offered");
        counts[v.listing as usize] += 1;
    }
    let of = |name| vehicle(w, name).map(|v| v.listing);
    assert_eq!(of("RSI_Skylark")?, Listing::Base);
    assert_eq!(of("RSI_Constellation_Mk5_Centaurus")?, Listing::Edition);
    // 218, 25 and 58 on LIVE 5.0.
    let [base, edition, reward] = counts;
    assert!(base >= 200 && edition >= 15 && reward >= 40, "{counts:?}");
    Ok(format!("{base} base, {edition} editions, {reward} rewards"))
}

/// The parts whose loss destroys the ship.
fn vital_parts(w: &World) -> Outcome {
    let vital = |name: &str| -> Result<Vec<(&str, f32)>, String> {
        let parts = vehicle(w, name)?.hull.iter();
        let vital = parts.filter(|p| p.destroys_vehicle);
        Ok(vital.map(|p| (p.name.as_str(), p.damage_max)).collect())
    };
    let centaurus = vital("RSI_Constellation_Mk5_Centaurus")?;
    assert_eq!(centaurus, [("geo_body", 45_000.0)]);
    let freelancer = vital("MISC_Freelancer")?;
    let names: Vec<&str> = freelancer.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, ["Nose", "Body", "Tail"]);
    Ok("the Centaurus's body; the Freelancer's nose, body and tail".into())
}

/// Models are ships of their own and editions are not, whatever their
/// insurance and names say.
fn same_ships(w: &World) -> Outcome {
    let ship = |name: &str| -> Result<Option<String>, String> {
        let v = vehicle(w, name)?;
        assert_ne!(v.listing, Listing::Variant, "{name} is not offered");
        Ok(v.same_ship_as.map(|g| w.name(&g)))
    };
    for own in [
        "DRAK_Golem",
        "DRAK_Golem_OX",
        "MISC_Prospector",
        "MISC_Fortune",
        "MISC_Freelancer",
        "MISC_Freelancer_MAX",
        "MISC_Freelancer_DUR",
        "MISC_Freelancer_MIS",
        "AEGS_Sabre",
        "AEGS_Sabre_Firebird",
        "AEGS_Sabre_Raven",
        "AEGS_Idris_M",
        "AEGS_Idris_P",
        "CRUS_Starfighter_Ion",
        "CRUS_Starfighter_Inferno",
        "GRIN_MTC",
        "GRIN_MDC",
        "RSI_Aurora_Mk2",
    ] {
        assert_eq!(ship(own)?, None, "{own}");
    }
    for (edition, of) in [
        ("AEGS_Gladius_Valiant", "AEGS_Gladius"),
        ("AEGS_Sabre_Comet", "AEGS_Sabre"),
        // Its own parts sit in changeable slots.
        ("MISC_Fortune_Teach", "MISC_Fortune"),
        // Its own gun does not.
        (
            "CRUS_Starfighter_Ion_Collector_Stealth",
            "CRUS_Starfighter_Ion",
        ),
        // One name, two hulls.
        ("RSI_Constellation_Taurus", "RSI_Constellation_Taurus_GS"),
        ("RSI_Constellation_Phoenix", "RSI_Constellation_Phoenix_GS"),
    ] {
        assert_eq!(ship(edition)?.as_deref(), Some(of), "{edition}");
    }
    let mut ships = 0;
    let mut editions = 0;
    let mut names = BTreeSet::new();
    for (g, v) in w.vehicles().iter() {
        if let Some(of) = v.same_ship_as {
            editions += 1;
            let of = w.vehicles().get(&of).ok_or("names no vehicle")?;
            let whole = v.listing != Listing::Variant
                && of.listing != Listing::Variant
                && of.same_ship_as.is_none();
            assert!(whole, "{} is an edition of an edition", w.name(g));
        } else if v.listing != Listing::Variant {
            ships += 1;
            let name = v.name_key.as_ref().and_then(|k| w.locale().resolve(k));
            assert!(names.insert(name), "two ships are called {name:?}");
        }
    }
    Ok(format!("{ships} ships, {editions} editions of them"))
}

/// The game's own loadouts obey [`fits`] where the player can change them.
fn stock_fits(w: &World) -> Outcome {
    // [misfits, all], on ports the player can change and on locked ones.
    let mut counts = [[0u32; 2]; 2];
    for (g, _) in offered(w) {
        for slot in slots(w, g) {
            if let Some(fits) = slot.fits {
                let [bad, all] = &mut counts[usize::from(!slot.open)];
                *bad += u32::from(!fits);
                *all += 1;
            }
        }
    }
    let percent = counts.map(|[bad, all]| 100.0 * f64::from(bad) / f64::from(all.max(1)));
    assert!(percent[0] < 2.0, "{counts:?}");
    let [[_, open], [_, locked]] = counts;
    Ok(format!(
        "{:.1} % of {open} misfit on changeable ports, {:.1} % of {locked} on locked ones",
        percent[0], percent[1]
    ))
}

/// A salvage ship keeps its head, and the player changes the modules in it.
fn salvage_slots(w: &World) -> Outcome {
    let mut ships = BTreeSet::new();
    let (mut heads, mut modules) = (0, 0);
    for (guid, _) in offered(w) {
        let name = w.name(guid);
        let slots = slots(w, guid);
        let only_heads = |s: &&Slot| {
            let mut types = s.port.types.iter();
            !s.port.types.is_empty() && types.all(|t| t.item_type == EItemType::SalvageHead)
        };
        for head in slots.iter().filter(only_heads) {
            let at = format!("{name} {}", head.path);
            assert!(!head.open, "{at} can be changed");
            // Not a mount for tractor beams, which share the item type.
            assert!(head.holds(w, EItemType::SalvageHead), "{at} has no head");
            let below = format!("{}/", head.path);
            let inside = slots.iter().filter(|s| s.path.starts_with(&below));
            let open = inside
                .filter(|s| s.open && s.holds(w, EItemType::SalvageModifier))
                .count();
            assert!(open > 0, "{at}: no module can be changed");
            heads += 1;
            modules += open;
            ships.insert(name.clone());
        }
    }
    for ship in [
        "MISC_Fortune",
        "DRAK_Vulture",
        "ARGO_MOTH",
        "AEGS_Reclaimer",
    ] {
        assert!(ships.contains(ship), "{ship} has no salvage head");
    }
    let records = ships.len();
    Ok(format!(
        "{heads} heads fixed, {modules} modules changeable, on {records} records"
    ))
}

/// The item types a player's insurance replaces hold the salvage modules and
/// not the head, which is why its port is locked. A head on the list means it
/// can be changed now: look at `is_editable` again.
fn salvage_heads(w: &World) -> Outcome {
    let db = w.datacore.db();
    let mut insured = BTreeSet::new();
    for record in db.all_records() {
        if record.type_name() != Some("ItemRecoveryConfigurationParams") {
            continue;
        }
        for v in record
            .as_instance()
            .get_array("Insurable")
            .into_iter()
            .flatten()
        {
            let (Value::StrongPointer(Some(r)) | Value::ClassRef(r)) = v else {
                continue;
            };
            let condition = db.instance(r.struct_index, r.instance_index);
            if let Some(Value::Enum(kind)) = condition.get("type") {
                insured.insert(kind.to_string());
            }
        }
    }
    for kind in ["SalvageModifier", "WeaponMining", "MiningModifier"] {
        assert!(insured.contains(kind), "{kind} is not in {insured:?}");
    }
    assert!(
        !insured.contains("SalvageHead"),
        "salvage heads are insured"
    );
    Ok(format!("{} insured types", insured.len()))
}

/// A port that says `editable` below a locked one can be changed: the
/// 100i's missiles.
fn slots_below(w: &World) -> Outcome {
    let slots = slots(w, &w.entity("ORIG_100i")?);
    let missiles: Vec<bool> = (slots.iter())
        .filter(|s| s.holds(w, EItemType::Missile))
        .map(|s| s.open)
        .collect();
    let open = !missiles.is_empty() && missiles.iter().all(|o| *o);
    assert!(open, "{missiles:?}");
    Ok(format!("{} missiles", missiles.len()))
}
