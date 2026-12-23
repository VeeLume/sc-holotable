//! `sc-locations`.

use sc_extract::{Guid, RecordCollection};
use sc_locations::{JumpLinks, LocationKind, ObjectContainers};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("locations::waypoints", waypoints),
    ("locations::waypoint_anchors", waypoint_anchors),
    ("locations::bodies", bodies),
    ("locations::orbits", orbits),
    ("locations::jump_links", jump_links),
];

/// Murphy's Navigation Tool v2.742, OM radius in m, by body container id
/// (Stanton 4.0, Pyro 4.2). Arial, Aberdeen and Magda are left out: their
/// obstruction rose after the 4.0 table.
const MURPHY_OM: &[(&str, f64)] = &[
    ("stanton1", 1_436_814.0),
    ("stanton1d", 475_276.7),
    ("stanton2", 10_673_165.7),
    ("stanton2a", 383_352.9),
    ("stanton2b", 432_850.7),
    ("stanton2c", 458_306.1),
    ("stanton3", 1_151_455.6),
    ("stanton3a", 331_027.3),
    ("stanton3b", 415_879.9),
    ("stanton4", 1_439_593.4),
    ("stanton4a", 355_068.7),
    ("stanton4b", 492_487.6),
    ("stanton4c", 316_884.2),
    ("pyro1", 603_546.0),
    ("pyro2", 770_140.0),
    ("pyro3", 606_657.0),
    ("pyro4", 475_842.0),
    ("pyro5", 11_161_073.5),
    ("pyro5a", 571_683.3),
    ("pyro5b", 532_988.9),
    ("pyro5c", 625_183.3),
    ("pyro5d", 570_368.0),
    ("pyro5e", 674_213.1),
    ("pyro5f", 656_054.5),
    ("pyro6", 424_365.0),
];

/// Ariel sits its `OrbitalRadius` from Hurston, each system has its own
/// frame, and travel ends at the arrival radius.
fn waypoints(w: &World) -> Outcome {
    let waypoints = w.waypoints();
    let find = |n: &str, kind: LocationKind| -> Result<Guid, String> {
        (waypoints.iter())
            .find(|(_, p)| p.kind == kind && p.display_name(w.locale()) == Some(n))
            .map(|(g, _)| *g)
            .ok_or(format!("no {n}"))
    };
    let hurston = find("Hurston", LocationKind::Planet)?;
    let crusader = find("Crusader", LocationKind::Planet)?;
    let monox = find("Monox", LocationKind::Planet)?;
    // The locale spells Ariel "Arial".
    let ariel = find("Arial", LocationKind::Moon)?;
    let orbit = waypoints.distance(&hurston, &ariel).ok_or("Ariel")?;
    assert!((orbit - 52_658_856.0).abs() < 10.0, "Ariel at {orbit} m");
    assert_eq!(waypoints.distance(&hurston, &monox), None);
    let h = waypoints.get(&hurston).ok_or("Hurston")?;
    assert_eq!(h.quantum.arrival_radius, 1_050_000.0);
    assert!(waypoints.travel(&crusader, &hurston) < waypoints.distance(&crusader, &hurston));
    Ok(format!("{} waypoints", waypoints.len()))
}

/// Two outposts on one body are exactly as far apart as their authored
/// offsets say, and a station on a body is anchored to it.
fn waypoint_anchors(w: &World) -> Outcome {
    let on_body = |kind: LocationKind| {
        let mut v: Vec<_> = (w.waypoints().values())
            .filter(|p| p.kind == kind && p.anchor.is_some_and(|g| w.bodies().contains(&g)))
            .collect();
        v.sort_by_key(|p| (p.anchor.map(|g| g.to_string()), p.guid.to_string()));
        v
    };
    let outposts = on_body(LocationKind::Outpost);
    let mut pairs = 0;
    for pair in outposts.windows(2).filter(|p| p[0].anchor == p[1].anchor) {
        let (a, b) = (pair[0], pair[1]);
        let (p, q) = (a.local.ok_or("no offset")?, b.local.ok_or("no offset")?);
        let exact = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
        assert_eq!(w.waypoints().distance(&a.guid, &b.guid), Some(exact));
        pairs += 1;
    }
    assert!(pairs > 0, "no two outposts on one body");
    let stations = on_body(LocationKind::Manmade).len();
    assert!(stations > 0, "no station on a body");
    Ok(format!("{pairs} outpost pairs, {stations} stations"))
}

/// Every body turns about `0,0,1`, has a radius and an atmosphere, and its
/// orbital markers reproduce Murphy's table to 50 m.
fn bodies(w: &World) -> Outcome {
    let mut checked = 0;
    for b in w.bodies().values() {
        let id = b.short_id();
        assert_eq!(b.axis, [0.0, 0.0, 1.0], "{id} turns about another axis");
        assert!(b.radius > 0.0 && b.atmosphere_height.is_some(), "{id}");
        let murphy = MURPHY_OM.iter().find(|(m, _)| *m == id);
        if let (Some((_, m)), Some(om)) = (murphy, b.om_radius()) {
            assert!((om - m).abs() < 50.0, "{id}: OM {om} vs Murphy {m}");
            checked += 1;
        }
    }
    assert_eq!(checked, MURPHY_OM.len(), "a reference body is missing");
    Ok(format!("{} bodies", w.bodies().len()))
}

/// Every Stanton moon sits where its own orbit component says, relative to
/// its planet: a parent's rotation left out fails this. Pyro's components
/// disagree with its placements in the data, so they are no check.
fn orbits(w: &World) -> Outcome {
    let systems = ObjectContainers::systems(&w.assets, 0)?;
    let mut checked = 0;
    for b in w.bodies().values() {
        let id = b.short_id();
        let placed = systems.iter().find(|(_, p)| {
            p.starmap_guid() == Some(b.guid) && p.socpak().ends_with("system.socpak")
        });
        let Some((at, p)) = placed.filter(|_| id.starts_with("stanton")) else {
            continue;
        };
        let origin = (systems.parent_entity(at)).and_then(|p| systems.get(p).position());
        let (Some(orbit), Some(origin)) = (p.orbit(), origin) else {
            continue;
        };
        let (dx, dy) = (b.position[0] - origin[0], b.position[1] - origin[1]);
        let radius = dx.hypot(dy);
        let angle = dy.atan2(dx).to_degrees().rem_euclid(360.0);
        let turn = (angle - orbit.angle.rem_euclid(360.0) + 540.0).rem_euclid(360.0) - 180.0;
        assert!(
            (radius / orbit.radius - 1.0).abs() < 0.01 && turn.abs() < 1.0,
            "{id}: {radius:.0} m at {angle:.2}° vs orbit {:.0} m at {:.2}°",
            orbit.radius,
            orbit.angle
        );
        checked += 1;
    }
    assert!(checked >= 12, "only {checked} moons");
    Ok(format!("{checked} orbits"))
}

/// Stanton, Pyro and Nyx link both ways.
fn jump_links(w: &World) -> Outcome {
    let links = JumpLinks::build(&w.assets)?;
    for l in links.values() {
        let back = links.get(&l.exit).map(|r| r.exit == l.entry);
        assert_eq!(back, Some(true), "{} is one-way", w.name(&l.entry));
    }
    assert!(links.len() >= 4, "{} links", links.len());
    Ok(format!("{} links", links.len()))
}
