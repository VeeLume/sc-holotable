//! `sc-locations`.

use std::collections::{HashMap, HashSet};

use sc_extract::{Guid, ProxyShape, RecordCollection};
use sc_locations::{
    Amenities, AmenityKind, InteriorRoot, JumpLinks, LocationInterior, LocationKind,
    ObjectContainers, PadSize, Transform,
};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("locations::waypoints", waypoints),
    ("locations::waypoint_anchors", waypoint_anchors),
    ("locations::bodies", bodies),
    ("locations::orbits", orbits),
    ("locations::jump_links", jump_links),
    ("locations::kinds", kinds),
    ("locations::amenities", amenities),
    ("locations::interior", interior),
    ("locations::interior_nested", interior_nested),
    ("locations::interior_roots", interior_roots),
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

/// Every star-map type and every kind of service has a variant, and Lagrange
/// points have their own.
fn kinds(w: &World) -> Outcome {
    let store = w.datacore.records();
    for h in store.records.multi_feature.star_map_object_type.values() {
        let name = &h.get(&store.pools).ok_or("no type record")?.name;
        let kind = LocationKind::from_dcb_str(name);
        assert!(!matches!(kind, LocationKind::Unrecognized(_)), "{name:?}");
    }
    for a in Amenities::build(store).values() {
        assert!(!matches!(a.kind, AmenityKind::Unrecognized(_)), "{a:?}");
        assert!(a.display_name(w.locale()).is_some(), "{a:?} has no text");
    }
    // The points themselves are right below the star, five per planet.
    let points = w.locations().values().filter(|l| {
        let parent = l.parent.and_then(|p| w.locations().get(&p));
        l.kind == LocationKind::LagrangePoint
            && parent.is_some_and(|p| p.kind == LocationKind::Star)
    });
    let points = points.count();
    assert!(points > 0 && points % 5 == 0, "{points} Lagrange points");
    Ok(format!("{points} Lagrange points"))
}

/// Lorville lists what a landing zone has, and every entry a place names is
/// a record.
fn amenities(w: &World) -> Outcome {
    let amenities = Amenities::build(w.datacore.records());
    let named = |n: &str| {
        let mut all = w.locations().values();
        all.find(|l| l.display_name(w.locale()) == Some(n) && !l.amenities.is_empty())
    };
    let lorville = named("Lorville").ok_or("Lorville lists nothing")?;
    let kinds: Vec<_> = amenities.of(lorville).map(|a| a.kind.clone()).collect();
    for kind in [
        AmenityKind::Hangar(PadSize::ExtraLarge),
        AmenityKind::Hospital,
        AmenityKind::CommodityFreightElevator,
    ] {
        assert!(kinds.contains(&kind), "Lorville has no {kind:?}: {kinds:?}");
    }
    let mut places = 0;
    let mut refineries = 0;
    for l in w.locations().values().filter(|l| !l.amenities.is_empty()) {
        places += 1;
        assert_eq!(amenities.of(l).count(), l.amenities.len(), "{}", l.guid);
        let refines = amenities.of(l).any(|a| a.kind == AmenityKind::Refinery);
        refineries += usize::from(refines);
    }
    assert!(places > 0 && refineries > 0);
    Ok(format!("{places} places, {refineries} with a refinery"))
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

const CHECKMATE: &str =
    "objectcontainers/pu/loc/mod/pyro/station/ser/reststop_opendungeon/p2l4_contestedzone.socpak";
const UNDERGROUND: &str = "objectcontainers/pu/loc/mod/ugf/util/layout/ugf_utl_int_001.socpak";

fn apply(m: &Transform, p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| m[r][3] + (0..3).map(|k| m[r][k] * p[k]).sum::<f64>())
}

/// Checkmate, whole: its walkable floor lies on its collision shapes, which
/// takes the right frame for both, and round shapes have the volume the
/// file gives them.
fn interior(w: &World) -> Outcome {
    let site = LocationInterior::read(&w.assets, &[InteriorRoot::new(CHECKMATE)], 5_000.0)?;
    assert!(site.unread.is_empty(), "{:?}", site.unread);
    // What the floor map prototype read on its own from LIVE 5.0; it counts
    // a container that is an `ObjectContainerModifier` as an entity, too.
    assert_eq!(
        (
            site.containers.len(),
            site.brushes.len(),
            site.geometry.len(),
            site.entities.len(),
        ),
        (539, 92_446, 3_607, 9_485),
        "LIVE 5.0's Checkmate"
    );
    let areas = site.entities.iter().flat_map(|e| &e.area);
    let links = site.entities.iter().map(|e| e.links.len()).sum::<usize>();
    let members = areas.map(|a| a.entities.len()).sum::<usize>();
    // The prototype counts 688 members, 6 of them left over from a copy.
    assert_eq!((links, members), (1_027, 682), "LIVE 5.0's Checkmate");

    let mut round = 0;
    for s in site.geometry.iter().flat_map(|g| &g.shapes) {
        let pi = std::f32::consts::PI;
        let ball = |r: f32| 4.0 / 3.0 * pi * r.powi(3);
        let tube = |r: f32, h: f32| 2.0 * pi * r * r * h;
        let volume = match s.shape {
            ProxyShape::Sphere { radius, .. } => ball(radius),
            ProxyShape::Cylinder {
                radius,
                half_height,
                ..
            } => tube(radius, half_height),
            ProxyShape::Capsule {
                radius,
                half_height,
                ..
            } => tube(radius, half_height) + ball(radius),
            _ => continue,
        };
        round += 1;
        let off = (volume - s.volume).abs() / s.volume.max(1e-3);
        assert!(off < 0.01, "{:?}: {volume} against {}", s.shape, s.volume);
    }
    assert!(round > 1_000, "only {round} round shapes");

    // Collision triangles by the 2 m squares they are over.
    let cell = |v: f64| (v / 2.0).floor() as i32;
    let mut squares: HashMap<(i32, i32), Vec<[[f64; 3]; 3]>> = HashMap::new();
    for b in &site.brushes {
        for s in &site.geometry[b.geometry].shapes {
            let (corners, triangles) = s.triangles();
            let placed = |i: u32| apply(&b.transform, corners[i as usize].map(f64::from));
            for t in triangles.as_chunks::<3>().0 {
                let t = [placed(t[0]), placed(t[1]), placed(t[2])];
                let span = |k: usize| {
                    let low = t.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
                    let high = t.iter().map(|p| p[k]).fold(f64::MIN, f64::max);
                    cell(low)..=cell(high)
                };
                for x in span(0) {
                    for y in span(1) {
                        squares.entry((x, y)).or_default().push(t);
                    }
                }
            }
        }
    }
    // How far above or below `q` the triangle is, where it is at all.
    let distance = |[a, b, c]: &[[f64; 3]; 3], q: [f64; 3]| {
        let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        let u = ((b[1] - c[1]) * (q[0] - c[0]) + (c[0] - b[0]) * (q[1] - c[1])) / det;
        let v = ((c[1] - a[1]) * (q[0] - c[0]) + (a[0] - c[0]) * (q[1] - c[1])) / det;
        let inside = det.abs() > 1e-9 && u >= -0.01 && v >= -0.01 && u + v <= 1.01;
        inside.then(|| (u * a[2] + v * b[2] + (1.0 - u - v) * c[2] - q[2]).abs())
    };
    let (mut on, mut all) = (0, 0);
    for f in &site.floors {
        for t in f.indices.as_chunks::<3>().0 {
            let corner = |i: u32, k: usize| f64::from(f.positions[i as usize][k]);
            let q = std::array::from_fn(|k| t.iter().map(|&i| corner(i, k)).sum::<f64>() / 3.0);
            let under = squares.get(&(cell(q[0]), cell(q[1])));
            let mut near = under.into_iter().flatten().filter_map(|t| distance(t, q));
            all += 1;
            on += usize::from(near.any(|d| d < 0.3));
        }
    }
    assert!(all > 10_000, "only {all} floor triangles");
    assert!(on * 100 > all * 95, "{on} of {all} lie on something");
    Ok(format!("{on} of {all} floor triangles on collision"))
}

/// A container listed inside another one stands in that one's frame: this
/// corridor's second half is the same socpak at the same spot, turned round.
/// Read as the site's own child it would be some 40 m away.
fn interior_nested(w: &World) -> Outcome {
    let site = LocationInterior::read(&w.assets, &[InteriorRoot::new(UNDERGROUND)], 5_000.0)?;
    let half = (site.containers.iter())
        .find(|c| c.name == "conn_base_24m-295")
        .ok_or("no conn_base_24m-295")?;
    let other = &site.containers[half.parent.ok_or("it has no parent")?];
    assert_eq!(other.name, "conn_base_24m-294");
    assert_eq!(other.socpak, half.socpak);
    for (a, b) in half.transform.iter().zip(&other.transform).take(2) {
        assert!((a[3] - b[3]).abs() < 0.01, "not at the same spot");
        assert!(
            (a[0] + b[0]).abs() < 0.01 && (a[1] + b[1]).abs() < 0.01,
            "not turned"
        );
    }
    Ok(format!("{} containers", site.containers.len()))
}

/// The pieces of a surface site lie around its origin, upright, and no
/// place is built from a socpak that is not there, which would fail its read.
fn interior_roots(w: &World) -> Outcome {
    let systems = w.universe().containers();
    let (id, _) = (systems.iter())
        .find(|(_, p)| p.entity_name() == "UGF_SP_Thaquray")
        .ok_or("no Thaquray")?;
    let roots = systems.interior_roots(id);
    assert!(roots.len() > 30, "only {} pieces", roots.len());
    for r in &roots {
        let [x, y, z] = r.transform.map(|r| r[3]);
        assert!(
            x.hypot(y) < 500.0 && z.abs() < 50.0,
            "{} {x} {y} {z}",
            r.name
        );
        assert!(r.transform[2][2] > 0.99, "{} is tilted", r.name);
    }
    let there: HashSet<String> = w.socpaks().into_iter().collect();
    let (mut places, mut gone) = (0, Vec::new());
    for (id, p) in systems.iter().filter(|(_, p)| p.starmap_guid().is_some()) {
        let roots = systems.interior_roots(id);
        places += usize::from(!roots.is_empty());
        let missing = roots.into_iter().filter(|r| !there.contains(&r.socpak));
        gone.extend(missing.map(|r| format!("{} in {}", r.socpak, p.entity_name())));
    }
    assert!(places > 500, "only {places} places");
    assert!(
        gone.is_empty(),
        "{} missing: {:?}",
        gone.len(),
        gone.first()
    );
    let nowhere = InteriorRoot::new("objectcontainers/not/there.socpak");
    assert!(LocationInterior::read(&w.assets, &[nowhere], 1.0).is_err());
    // Any spelling of a path reads the same.
    let windows = format!("Data\\{}", UNDERGROUND.replace('/', "\\"));
    let site = LocationInterior::read(&w.assets, &[InteriorRoot::new(windows)], 1.0)?;
    assert!(!site.brushes.is_empty() || !site.entities.is_empty());
    Ok(format!("{places} places"))
}
