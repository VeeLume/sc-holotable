//! `sc-prospects`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use sc_extract::RecordCollection;
use sc_gathering::Providers;
use sc_locations::Body;
use sc_mining::{Compositions, Elements, QualityRoll, RockTypes};
use sc_prospects::Prospects;
use sc_resources::{Quality, Resources};
use sc_surface::{Ecosystems, ObjectPresets, Surface};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("prospects::visited", visited),
    ("prospects::every_body", every_body),
    ("prospects::no_limits", no_limits),
];

/// The deposits visited on Pyro II (LIVE 5.0, 2026-12-27) come out of the
/// game files and the shard's number alone: the three within 3 km of Sunset
/// Mesa and no other ore, and one found by chance on another shard. The
/// first tin rock holds what the scan showed.
fn visited(w: &World) -> Outcome {
    let body = (w.bodies().values())
        .find(|b| b.short_id() == "pyro2")
        .ok_or("no Pyro II")?;
    let ecosystems = Ecosystems::build(&w.assets)?;
    let presets = ObjectPresets::build(&w.assets)?;
    let surface =
        Surface::read_with_ground_types(&w.assets, &ecosystems, body)?.ok_or("no terrain")?;
    let providers = Providers::build(w.datacore.records(), w.paths());
    let provider = (w.providers().ground_provider(&body.guid))
        .and_then(|g| providers.get(g))
        .ok_or("no provider")?;
    let prospects = Prospects::build(&surface, provider, &presets).ok_or("no prospects")?;
    // Its name, how far it is and the seed of its point.
    let ore = |planet: u64, from: [f64; 3], distance: f64| {
        let mut found: Vec<_> = (prospects.near(planet, from, distance))
            .filter(|p| p.element.deposit.is_some())
            .collect();
        found.sort_by_key(|p| p.point.seed);
        found
    };
    let mesa = [373_539.798_854, -262_716.041_903, -269_591.417_313];
    let found = ore(990_425_190_437, mesa, 3_000.0);
    let seeds: Vec<u32> = found.iter().map(|p| p.point.seed).collect();
    let names: Vec<String> = (found.iter())
        .filter_map(|p| Some(w.name(&p.element.harvestable?)))
        .collect();
    assert_eq!(
        seeds,
        [1_307_337_004, 1_450_415_381, 1_979_936_187],
        "{names:?}"
    );
    assert!(
        names[0].ends_with("Glacosite") && names[2].ends_with("Glacosite"),
        "{names:?}"
    );
    assert!(names[1].contains("Tin"), "{names:?}");
    assert!(found[1].rocks().0 <= 4 && found[1].rocks().1 >= 4);

    let resources = Resources::build(w.datacore.records());
    let catalog = Quality::build(w.datacore.records());
    let quality = QualityRoll {
        elements: &Elements::build(&w.datacore, &resources),
        resources: &resources,
        catalog: &catalog,
        locations: &QualityRoll::locations_at(w.locations(), &body.guid),
    };
    let rock_types = RockTypes::build(&w.datacore);
    let compositions = Compositions::build(&w.datacore);
    let tin = (found[1].element.harvestable)
        .and_then(|h| rock_types.get(&h))
        .and_then(|r| compositions.get(&r.composition?))
        .ok_or("no composition")?;
    let rock: Vec<_> = (tin.roll_rock(found[1].rock(0), &quality).iter())
        .map(|e| ((e.fraction * 10_000.0) as u32, e.quality))
        .collect();
    assert_eq!(
        rock,
        [(1030, Some(704)), (4547, Some(340)), (585, Some(593))]
    );

    // Where a photo of its rocks was taken on foot.
    let photo = [-477_896.9, 229_573.5, -9_751.85];
    let chance = ore(990_453_205_422, photo, 30.0);
    let name = (chance.first())
        .and_then(|p| Some(w.name(&p.element.harvestable?)))
        .ok_or("the deposit found by chance is not there")?;
    assert!(name.ends_with("Glacosite"), "{name}");
    Ok(format!("{names:?} and {name}"))
}

/// Every body with a known terrain has a provider of its ground, and over
/// 4,000 km² of it about as many deposits as the provider's chances say.
fn every_body(w: &World) -> Outcome {
    let ecosystems = Ecosystems::build(&w.assets)?;
    let presets = ObjectPresets::build(&w.assets)?;
    let providers = Providers::build(w.datacore.records(), w.paths());
    let mut bodies: Vec<&Body> = w.bodies().values().collect();
    bodies.sort_by_key(|b| b.short_id().to_string());
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(Vec::new());
    let count = |body: &Body| -> Result<Option<(String, usize, f64)>, String> {
        let error = |e: sc_extract::Error| format!("{}: {e}", body.short_id());
        let surface =
            Surface::read_with_ground_types(&w.assets, &ecosystems, body).map_err(error)?;
        let Some(surface) = surface else {
            return Ok(None);
        };
        let Some(provider) = w.providers().ground_provider(&body.guid) else {
            return match surface.ground_type([1.0, 0.0, 0.0]) {
                None => Ok(None),
                Some(_) => Err(format!("{}: no provider", body.short_id())),
            };
        };
        let provider = providers.get(provider).ok_or("no such provider")?;
        let prospects = Prospects::build(&surface, provider, &presets).ok_or("no prospects")?;
        let (mut found, mut area) = (0, 0.0);
        for at in [[1.0, 0.2, 0.1], [-0.3, 1.0, -0.4]] {
            found += prospects.near(990_425_190_437, at, 25_000.0).count();
            let points = surface.ore_points(at, 25_000.0).into_iter().flatten();
            area += points.map(|p| p.cell_area).sum::<f64>();
        }
        let chance: f32 = (provider.groups.iter())
            .flat_map(|g| {
                g.elements.iter().map(|e| {
                    let size = e.cluster.as_ref().map_or(1.0, |c| c.average_size());
                    e.share * g.group_probability / size
                })
            })
            .sum();
        let expected = f64::from(chance) / 100.0 * area / 1_500_000.0;
        let areas = if provider.areas.is_empty() { "" } else { "*" };
        Ok(Some((
            format!("{}{areas}", body.short_id()),
            found,
            expected,
        )))
    };
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Some(body) = bodies.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let row = count(body);
                    rows.lock().expect("no panic holds it").push(row);
                }
            });
        }
    });
    let mut rows: Vec<_> = (rows.into_inner()?.into_iter())
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let text: Vec<String> = (rows.iter())
        .map(|(body, found, expected)| format!("{body} {found}/{expected:.0}"))
        .collect();
    let plain = || rows.iter().filter(|(body, ..)| !body.ends_with('*'));
    let found: usize = plain().map(|r| r.1).sum();
    let expected: f64 = plain().map(|r| r.2).sum();
    let off = (found as f64 - expected).abs() / expected.sqrt();
    assert!(off < 4.0, "{found} against {expected:.0}: {text:?}");
    assert_eq!(rows.len(), 25, "{text:?}");
    Ok(format!(
        "{found} deposits against {expected:.0} expected; found/expected, * where areas change \
         it: {}",
        text.join(", ")
    ))
}

/// The client also asks whether a deposit's slope and height limits hold. No
/// provider of a planet's ground has any, so the library leaves them out.
fn no_limits(w: &World) -> Outcome {
    let store = w.datacore.records();
    let providers = Providers::build(store, w.paths());
    let presets = &store.records.multi_feature.harvestable_preset;
    let mut checked = 0;
    for body in w.bodies().values() {
        let provider = w.providers().ground_provider(&body.guid);
        let Some(provider) = provider.and_then(|g| providers.get(g)) else {
            continue;
        };
        for element in provider.groups.iter().flat_map(|g| &g.elements) {
            let harvestable = element.harvestable.ok_or("no harvestable")?;
            let limits = (presets.get(&harvestable))
                .and_then(|h| h.get(&store.pools)?.transform_params?.get(&store.pools))
                .ok_or("no transform params")?;
            let name = w.name(&harvestable);
            assert_eq!((limits.min_slope, limits.max_slope), (0.0, 90.0), "{name}");
            let height = (limits.min_elevation, limits.max_elevation);
            assert_eq!(height, (-10_000.0, 10_000.0), "{name}");
            checked += 1;
        }
    }
    assert!(checked > 0);
    Ok(format!("{checked} entries"))
}
