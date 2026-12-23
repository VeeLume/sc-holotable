//! `sc-refining`.

use std::collections::HashSet;

use sc_extract::generated::DataForgeComponentParamsPtr;
use sc_extract::{Guid, RecordCollection};
use sc_locations::ObjectContainers;
use sc_refining::{
    Refineries, RefineryPlacements, RefiningProcesses, RefiningQuality, RefiningSpeed,
};

use crate::world::World;
use crate::{Check, Outcome};

pub const CHECKS: &[Check] = &[
    ("refining::processes", processes),
    ("refining::places", places),
    ("refining::crafters_are_player_placed", crafters),
];

/// Every speed x quality pair has a process.
fn processes(w: &World) -> Outcome {
    use RefiningQuality as Q;
    use RefiningSpeed as S;
    let processes = RefiningProcesses::build(&w.datacore);
    for speed in [S::Slow, S::Normal, S::Fast] {
        for quality in [Q::Wasteful, Q::Normal, Q::Careful] {
            let mut all = processes.values();
            let found = all.any(|p| p.speed == speed && p.quality == quality);
            assert!(found, "no {speed:?} / {quality:?} process");
        }
    }
    Ok(format!("{} processes", processes.len()))
}

/// Refineries reach at least 15 places.
fn places(w: &World) -> Outcome {
    let refineries = Refineries::build(&w.datacore);
    assert!(!refineries.is_empty(), "no refinery class");
    let placements = w.walk("refinery walk", || {
        RefineryPlacements::cook(&w.assets, &refineries)
    })?;
    let reached = placements.places().count();
    assert!(reached >= 15, "refineries reach only {reached} places");
    Ok(format!("{reached} places"))
}

/// No object container places a crafter (item fabricators and benches are
/// base-building items), so crafting has no star-map place.
fn crafters(w: &World) -> Outcome {
    let store = w.datacore.records();
    let crafts = |c: &DataForgeComponentParamsPtr| {
        matches!(c, DataForgeComponentParamsPtr::CrafterComponentParams(_))
    };
    let classes = store.records.multi_feature.entity_class_definition.iter();
    let crafters: HashSet<Guid> = classes
        .filter(|(_, h)| {
            let class = h.get(&store.pools);
            class.is_some_and(|e| e.components.iter().any(crafts))
        })
        .map(|(g, _)| *g)
        .collect();
    assert!(!crafters.is_empty(), "no crafter class");
    let (_, placed) = w.walk("crafter walk", || {
        ObjectContainers::walk(&w.assets, &w.socpaks(), |_, _, root| {
            root.find_all("Entity")
                .filter_map(|e| e.attr("EntityClassGUID")?.parse::<Guid>().ok())
                .filter(|g| crafters.contains(g))
                .collect::<Vec<_>>()
        })
    })?;
    assert!(placed.is_empty(), "placed by {:?}", placed.keys());
    Ok(format!("{} classes, none placed", crafters.len()))
}
