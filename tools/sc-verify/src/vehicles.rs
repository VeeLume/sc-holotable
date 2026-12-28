//! `sc-vehicles`.

use std::collections::{BTreeSet, HashMap};

use sc_extract::generated::{EFaceType, EItemType};
use sc_extract::{Guid, MeshGeometry, RecordCollection, Value, node_transforms};
use sc_vehicles::{
    Accelerations, Defense, Flight, Listing, Loadout, Mounted, Port, Quantum, ResourceProfiles,
    Vehicle, fits, flight_frames, is_editable,
};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("vehicles::centaurus", centaurus),
    ("vehicles::centaurus_figures", centaurus_figures),
    ("vehicles::accelerations", accelerations),
    ("vehicles::drag", drag),
    ("vehicles::listing", listing),
    ("vehicles::vital_parts", vital_parts),
    ("vehicles::same_ships", same_ships),
    ("vehicles::stock_fits", stock_fits),
    ("vehicles::salvage_slots", salvage_slots),
    ("vehicles::salvage_heads_are_not_insured", salvage_heads),
    ("vehicles::slots_below_locked_ones", slots_below),
    ("vehicles::helpers_the_hull_lacks", helpers_the_hull_lacks),
];

/// The Liberator's relay ports name a helper its hull does not have, and
/// their offset is from the ship's origin: two of them have a node of their
/// own too, in the same place.
fn helpers_the_hull_lacks(w: &World) -> Outcome {
    let guid = w.entity("ANVL_Liberator")?;
    let ship = vehicle(w, "ANVL_Liberator")?;
    let visual = w.visuals().get(&guid).ok_or("no visual")?;
    let hull =
        MeshGeometry::read_shape_level(&w.assets, ship.geometry.as_ref().ok_or("no hull")?, 2)?;
    let places = node_transforms(&hull.nodes);
    let node = |name: &str| {
        let at = (hull.nodes.iter()).position(|n| n.name.eq_ignore_ascii_case(name))?;
        Some(places[at].map(|row| row[3]))
    };
    let mut apart = Vec::new();
    for name in ["hardpoint_relay_garage", "hardpoint_relay_cockpit"] {
        let port = visual.port(name).ok_or(name)?;
        let helper = port.helper.as_deref().ok_or(name)?;
        assert_eq!(node(helper), None, "{name}: the hull has {helper}");
        let own = node(name).ok_or(name)?;
        let squares = own
            .iter()
            .zip(port.offset.position)
            .map(|(a, b)| (a - b).powi(2));
        let distance = squares.sum::<f32>().sqrt();
        assert!(distance < 0.6, "{name}: {distance} m apart");
        apart.push(format!("{distance:.2} m"));
    }
    Ok(format!("{} from the hull's nodes", apart.join(" and ")))
}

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

/// The Centaurus' mass, speeds, defences, fuel and quantum figures: what
/// spviewer shows, and the client's envelope for the quantum trip (spviewer's
/// older model has 2:46).
fn centaurus_figures(w: &World) -> Outcome {
    let near = |what: &str, got: f64, want: f64, tolerance: f64| {
        assert!((got - want).abs() <= tolerance, "{what}: {got}, not {want}");
    };
    let ship = vehicle(w, "RSI_Constellation_Mk5_Centaurus")?;
    let frames = flight_frames(&w.assets, ship);
    let (vehicles, components) = (w.vehicles(), w.components());
    let flight = Flight::compute(ship, &ship.stock, vehicles, w.items(), components, &frames)
        .ok_or("no flight controller")?;
    assert_eq!(ship.hull_mass(), Some(1_240_000.0));
    near("mass", flight.mass, 1_630_394.5, 5.0);
    let speeds = [
        flight.scm_speed,
        flight.boost_speed_forward,
        flight.max_speed,
    ];
    assert_eq!(speeds, [170.0, 365.0, 1075.0]);
    assert_eq!(flight.angular_velocity, [22.0, 35.0, 18.0]);
    assert_eq!(flight.angular_velocity_boosted, [33.0, 70.0, 27.0]);
    near("hydrogen, mains", flight.hydrogen_burn.main, 0.1294, 0.0005);
    near(
        "hydrogen, retros",
        flight.hydrogen_burn.retro,
        0.0519,
        0.0005,
    );
    near("hydrogen tanks", flight.hydrogen_capacity, 32.0, 1e-4);

    let d = Defense::compute(ship, &ship.stock, vehicles, components);
    assert_eq!((d.hull_health, d.armor_health), (170_500.0, Some(70_702.0)));
    let armor = d.armor.as_ref().and_then(|a| a.damage_multiplier);
    let armor = armor.ok_or("no armour")?;
    assert_eq!((armor.physical, armor.energy), (0.7, 0.5));
    let s = d.shield.as_ref().ok_or("no shield")?;
    let shield = (s.generators, s.max_health, s.max_regen);
    assert_eq!(shield, (2, 240_000.0, 12_350.0));
    assert_eq!((s.damaged_regen_delay, s.downed_regen_delay), (9.1, 16.9));
    let faces = d.emitter.as_ref().map(|e| &e.face_type);
    assert_eq!(faces, Some(&EFaceType::Quadrant));

    let profiles = ResourceProfiles::build(&w.datacore);
    let q =
        Quantum::compute(&ship.stock, vehicles, components, &profiles).ok_or("no quantum drive")?;
    near("quantum fuel per Mm", q.fuel_per_mm, 22e-6, 1e-12);
    near("quantum tank", q.fuel_capacity, 8.6, 1e-4);
    near("range, GM", q.range() / 1e9, 390.909, 0.001);
    near("31.92 GM, s", q.time(31.92e9), 170.58, 0.01);
    Ok("as spviewer shows them".into())
}

/// Accelerations as spviewer shows them on 5.0: forward, back, strafe, up,
/// down, then boosted, G. The Scorpius is not here: only its strafe differs
/// (4.9 and 6.6, not 5.33 and 7.19), and why is not known.
const SPVIEWER: [(&str, [f64; 5], [f64; 5]); 21] = [
    (
        "RSI_Constellation_Mk5_Centaurus",
        [4.9, 2.0, 2.5, 2.0, 2.0],
        [7.4, 2.4, 3.3, 2.6, 2.4],
    ),
    (
        "AEGS_Gladius",
        [13.6, 4.2, 9.9, 9.9, 4.9],
        [21.1, 5.9, 12.9, 12.9, 6.6],
    ),
    (
        "ANVL_Arrow",
        [13.5, 4.5, 10.8, 10.8, 5.2],
        [20.9, 6.3, 14.0, 14.0, 7.0],
    ),
    (
        "ARGO_MOLE",
        [4.9, 3.4, 3.0, 3.0, 2.9],
        [6.9, 4.7, 3.9, 4.2, 3.8],
    ),
    (
        "ARGO_MOTH",
        [5.0, 3.4, 3.0, 3.0, 3.0],
        [7.0, 4.7, 3.9, 4.2, 3.9],
    ),
    (
        "AEGS_Avenger_Titan",
        [14.9, 3.8, 5.8, 5.8, 3.8],
        [25.0, 4.9, 7.8, 7.8, 5.1],
    ),
    (
        "ANVL_Terrapin",
        [9.2, 2.4, 3.0, 3.4, 3.4],
        [13.8, 3.4, 3.6, 4.4, 4.8],
    ),
    (
        "KRIG_P52_Merlin",
        [16.5, 3.5, 6.0, 5.9, 4.5],
        [27.2, 4.5, 8.1, 8.0, 6.1],
    ),
    (
        "MISC_Reliant",
        [11.6, 5.2, 7.9, 7.9, 7.9],
        [18.0, 7.3, 10.5, 10.3, 10.7],
    ),
    (
        "DRAK_Cutlass_Black",
        [10.3, 3.8, 8.0, 8.0, 4.1],
        [15.5, 5.3, 10.8, 10.4, 5.7],
    ),
    (
        "MISC_Freelancer",
        [6.0, 2.5, 4.5, 4.5, 3.0],
        [7.8, 3.5, 6.1, 6.3, 4.1],
    ),
    (
        "AEGS_Hammerhead_GS",
        [5.5, 2.0, 2.5, 2.5, 2.6],
        [8.3, 2.4, 3.4, 3.3, 3.1],
    ),
    (
        "AEGS_Reclaimer",
        [2.0, 1.5, 1.0, 2.0, 2.0],
        [2.7, 2.1, 1.3, 2.8, 2.6],
    ),
    (
        "DRAK_Caterpillar",
        [3.8, 1.5, 2.5, 2.5, 1.5],
        [5.1, 2.1, 3.3, 3.5, 2.0],
    ),
    (
        "CNOU_Nomad",
        [10.1, 3.5, 6.0, 7.7, 4.7],
        [15.7, 4.9, 7.8, 10.0, 6.3],
    ),
    (
        "ANVL_Carrack",
        [3.8, 1.5, 1.1, 2.0, 1.1],
        [5.7, 1.8, 1.5, 2.6, 1.3],
    ),
    (
        "CRUS_Starlifter_C2",
        [4.8, 1.9, 2.4, 2.4, 2.4],
        [7.2, 2.3, 3.2, 3.1, 2.9],
    ),
    (
        "DRAK_Vulture",
        [5.6, 3.0, 4.1, 4.1, 3.0],
        [7.3, 4.2, 5.5, 5.7, 4.1],
    ),
    (
        "MISC_Prospector",
        [5.0, 3.8, 3.0, 3.5, 3.5],
        [7.0, 5.3, 3.9, 4.9, 4.5],
    ),
    (
        "ESPR_Prowler",
        [9.1, 3.0, 4.1, 5.1, 5.1],
        [13.6, 4.2, 4.9, 6.6, 7.1],
    ),
    (
        "ARGO_MPUV_1T",
        [4.9, 2.9, 1.6, 4.9, 2.0],
        [6.9, 3.9, 2.1, 6.4, 2.6],
    ),
];

/// The accelerations against [`SPVIEWER`], up to one factor per ship:
/// spviewer has some with another mass. And no ship lacks thrust in a
/// direction.
fn accelerations(w: &World) -> Outcome {
    let mut hulls = HashMap::new();
    let mut flight = |v: &Vehicle| {
        let read = || flight_frames(&w.assets, v);
        let frames = hulls.entry(v.geometry.clone()).or_insert_with(read);
        Flight::compute(v, &v.stock, w.vehicles(), w.items(), w.components(), frames)
    };
    let five = |a: Accelerations| [a.forward, a.backward, a.right, a.up, a.down];
    let mut wrong = Vec::new();
    for (name, still, boosted) in SPVIEWER {
        let f = flight(vehicle(w, name)?).ok_or_else(|| format!("{name}: no controller"))?;
        let (Some(a), Some(b)) = (f.acceleration, f.acceleration_boosted) else {
            return Err(format!("{name}: a thruster has no helper").into());
        };
        let got = [five(a), five(b)].concat();
        let want = [still, boosted].concat();
        let factor = got[5] / want[5];
        let fits = |(g, w): (&f64, &f64)| (g / factor - w).abs() <= 0.06 + 0.03 * w;
        if !(0.9..1.1).contains(&factor) || !got.iter().zip(&want).all(fits) {
            wrong.push(format!("{name}: {got:.2?}, not {want:.2?}"));
        }
    }
    let (mut all, mut lacking) = (0, Vec::new());
    for (g, v) in w.vehicles().listed() {
        let Some(f) = flight(v) else { continue };
        all += 1;
        let sides = f.acceleration.map(|a| (five(a), a.left));
        if sides.is_none_or(|(five, left)| left == 0.0 || five.contains(&0.0)) {
            lacking.push(w.name(g));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(lacking.is_empty(), "no thrust some way: {lacking:?}");
    Ok(format!(
        "{} as spviewer has them, {all} in all",
        SPVIEWER.len()
    ))
}

/// What air does to ships: a Hermes flown in the game (LIVE 5.0, 2026-12-27)
/// lost 7.3e-4 of `density * speed²` in m/s², and at full thrust flew level
/// where that product was 29,000 to 29,300. Every ship is slowed, but for the
/// few that name no surface.
fn drag(w: &World) -> Outcome {
    let flight = |v: &Vehicle| {
        let frames = flight_frames(&w.assets, v);
        Flight::compute(
            v,
            &v.stock,
            w.vehicles(),
            w.items(),
            w.components(),
            &frames,
        )
    };
    let hermes = flight(vehicle(w, "RSI_Hermes")?).ok_or("no controller")?;
    let slowed = hermes.drag(1.0, 1.0);
    assert!((slowed / 7.3e-4 - 1.0).abs() < 0.02, "{slowed}");
    let forward = hermes.acceleration.ok_or("no thrust")?.forward * 9.80665;
    let level = forward * hermes.thrust_share(1.5) / slowed;
    assert!((28_500.0..30_000.0).contains(&level), "{level}");

    // For the report only: at which throttle, limiter setting and density
    // these were flown is not known.
    let mut others = String::new();
    for (name, seen) in [
        ("RSI_Constellation_Mk5_Centaurus", 23_400.0),
        ("DRAK_Golem_OX", 40_900.0),
    ] {
        let f = flight(vehicle(w, name)?).ok_or("no controller")?;
        let forward = f.acceleration.ok_or("no thrust")?.forward * 9.80665;
        let level = forward * f.thrust_share(1.5) / f.drag(1.0, 1.0);
        others += &format!(" {name} {level:.0}, flown {seen:.0};");
    }

    let (mut all, mut free, mut fastest) = (0, Vec::new(), Vec::new());
    for (g, v) in w.vehicles().listed() {
        // Only the figures of the flight controller count here.
        let none = HashMap::new();
        let Some(f) = Flight::compute(v, &v.stock, w.vehicles(), w.items(), w.components(), &none)
        else {
            continue;
        };
        all += 1;
        let share = [0.0, 0.75, 1.5, 9.0].map(|d| f.thrust_share(d));
        assert!(
            share[0] == 1.0 && share[1] < 1.0 && share[2] < share[1] && share[3] == share[2],
            "{}: {share:?}",
            w.name(g)
        );
        if f.drag_area == 0.0 {
            free.push(w.name(g));
        } else {
            fastest.push((f.drag(1.0, 100.0), w.name(g)));
        }
    }
    fastest.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(free.len() < all / 10, "no drag: {free:?}");
    let [least, most] = [fastest.first(), fastest.last()].map(|f| f.map(|(a, n)| (n, a)));
    Ok(format!(
        "the Hermes {slowed:.2e}, level at {level:.0};{others} {all} in all, {free:?} without; m/s² at 100 m/s in 1 kg/m³ from {least:?} to {most:?}"
    ))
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
