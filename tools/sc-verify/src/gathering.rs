//! `sc-gathering`.

use std::collections::BTreeSet;

use sc_extract::{Guid, RecordCollection};
use sc_gathering::{ProviderLocations, Providers, Site};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("gathering::provider_places", provider_places),
    ("gathering::full_walk_agrees", full_walk_agrees),
    ("gathering::field_markers", field_markers),
];

/// What a place is called, else its record's name.
fn place(w: &World, g: &Guid) -> String {
    (w.locations().get(g))
        .and_then(|l| l.display_name(w.locale()))
        .map_or_else(|| w.name(g), str::to_string)
}

fn providers(w: &World) -> Vec<(String, Guid)> {
    let providers = Providers::build(w.datacore.records(), w.paths());
    let mut out: Vec<_> = providers.guids().map(|g| (w.name(g), *g)).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Yela's ring shares Yela's socpak and maps to Yela; the Nyx belts' gas
/// clouds sit in unnamed ring segments whose `parentGUID` is the Nyx star, so
/// they map to Nyx (no placement names `StarMapObject.GlaciemRing` or
/// `KeegerBelt`). Six providers have no place: their socpaks (`akirocluster`,
/// `miningasteroid_004` / `_006`, `gas_lrg_01`) are included by nothing and
/// named by no DCB string, and two are in no object container at all. Taken
/// as development leftovers (not in the game, 2026-10).
fn provider_places(w: &World) -> Outcome {
    let rows = providers(w);
    let mut unplaced = Vec::new();
    let mut seen = 0;
    for (name, guid) in &rows {
        let places: Vec<String> = (w.providers().locations_of(guid).iter())
            .map(|g| place(w, g))
            .collect();
        let want = match name.as_str() {
            "HPP_Stanton2c_Belt" | "HPP_Stanton2c" => Some("Yela"),
            "HPP_Nyx_GlaciemRing" | "HPP_Nyx_KeegerBelt" => Some("Nyx"),
            _ => None,
        };
        if let Some(want) = want {
            assert!(places.iter().any(|p| p == want), "{name}: {places:?}");
            seen += 1;
        }
        if places.is_empty() {
            unplaced.push(name.as_str());
        }
    }
    assert_eq!(seen, 4);
    assert_eq!(
        unplaced,
        [
            "HPP_Lagrange_G",
            "HPP_Lagrange_Occupied",
            "HPP_Pyro_AkiroCluster",
            "HPP_ResourceRush_Gold",
            "HPP_ResourceRush_Gold_HighDensity",
            "HPP_SpaceDerelict_General",
        ]
    );
    Ok(format!("{} providers", rows.len()))
}

/// The walk from the solar systems finds nothing the walk over every object
/// container lacks. The other way round (4.10) the full walk adds only what
/// no live system includes: the orphaned `nyx/delamar`, Arena Commander's
/// `ea/jerichostation` and `ellis3`.
fn full_walk_agrees(w: &World) -> Outcome {
    let full = w.walk("full provider walk", || {
        ProviderLocations::cook_from(&w.assets, &w.socpaks())
    })?;
    let mut same = 0;
    let rows = providers(w);
    for (name, guid) in &rows {
        let names = |l: &ProviderLocations| -> BTreeSet<String> {
            l.locations_of(guid).iter().map(|g| place(w, g)).collect()
        };
        let (walked, all) = (names(w.providers()), names(&full));
        let extra: Vec<_> = walked.difference(&all).collect();
        assert!(extra.is_empty(), "{name}: only in the walk: {extra:?}");
        same += usize::from(walked == all);
    }
    Ok(format!("{same} of {} the same", rows.len()))
}

/// The Glaciem Ring, the Keeger Belt and the Aaron Halo have a marker that
/// quantum travel targets, and some site is reached through an anchor. The
/// Halo lies outside any segment: its ring shape is what holds the Wikelo
/// Emporium Selo Station.
fn field_markers(w: &World) -> Outcome {
    let mut anchored = 0;
    let mut checked = 0;
    for (name, provider) in providers(w) {
        let target = |g: &Guid| w.waypoints().contains(g);
        let sites = w.providers().sites_of(&provider);
        anchored += (sites.iter())
            .filter(|s| !target(&s.place) && s.anchors.iter().any(target))
            .count();
        let star = |s: &&Site| {
            let l = w.locations().get(&s.place);
            l.is_some_and(|l| l.parent.is_none())
        };
        let at_star: Vec<&Site> = sites.iter().filter(star).collect();
        let markers: BTreeSet<String> = (at_star.iter())
            .flat_map(|s| &s.markers)
            .filter(|g| target(g))
            .map(|g| place(w, g))
            .collect();
        match name.as_str() {
            "HPP_Nyx_GlaciemRing" | "HPP_Nyx_KeegerBelt" => {
                assert!(!markers.is_empty(), "{name}: no quantum marker");
                checked += 1;
            }
            "HPP_AaronHalo" => {
                assert!(at_star.iter().any(|s| s.ring.is_some()), "no ring shape");
                let selo = markers.contains("Wikelo Emporium Selo Station");
                assert!(selo, "the Aaron Halo's markers: {markers:?}");
                checked += 1;
            }
            _ => {}
        }
    }
    assert_eq!(checked, 3);
    assert!(anchored > 0, "no site reached through an anchor");
    Ok(format!("3 fields, {anchored} sites under an anchor"))
}
