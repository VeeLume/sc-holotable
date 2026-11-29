//! The Building Blocks canvases an entity displays: a ship's HUD projector
//! names its HUD root canvas, an MFD its screens.
//!
//! An entity's `UIBuildingBlocksEntityComponentParams` holds render layers;
//! each layer's views (its default view first) name a canvas through their
//! `UIGraph_BuildingBlocksContextComponent`. Read the canvas with
//! `sc_ui::Canvases`; a HUD projector's root canvas is a scene in metres in
//! the projector's frame, whose cards host the dashboards
//! (`sc_ui::Surface::hosted_card`).
//!
//! ```no_run
//! use sc_vehicles::{Displays, HullGeometry, RecordCollection};
//!
//! # fn demo(datacore: &sc_extract::Datacore, hull: &HullGeometry) {
//! let displays = Displays::build(datacore);
//! for p in &hull.placements {
//!     for view in displays.get(&p.item).map_or(&[][..], |d| &d.views) {
//!         println!("{} shows {} on layer {}", p.path, view.canvas, view.layer);
//!     }
//! }
//! # }
//! ```

use std::collections::HashMap;

use sc_extract::generated::DataForgeComponentParamsPtr;
use sc_extract::{Datacore, Guid, RecordCollection};
use serde::{Deserialize, Serialize};

/// What one entity displays.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Display {
    /// Every view of every render layer, layers in order, each layer's
    /// default view first; a canvas named twice in a layer is listed once.
    pub views: Vec<View>,
}

/// One `BuildingBlocksView` of a render layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// The layer's `layerName` (`_primary`).
    pub layer: String,
    /// The view's `name`; empty for most default views.
    pub name: String,
    /// The `BuildingBlocks_Canvas` record it shows.
    pub canvas: Guid,
}

/// Every entity that displays Building Blocks canvases, keyed by
/// `EntityClassDefinition` GUID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Displays {
    by_guid: HashMap<Guid, Display>,
}

impl Displays {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read every entity's Building Blocks layers.
    pub fn build(datacore: &Datacore) -> Self {
        let store = datacore.records();
        let pools = &store.pools;
        let mut by_guid = HashMap::new();
        for (&guid, h) in &store.records.multi_feature.entity_class_definition {
            let Some(ecd) = h.get(pools) else {
                continue;
            };
            let mut views = Vec::new();
            for c in &ecd.components {
                let DataForgeComponentParamsPtr::UIBuildingBlocksEntityComponentParams(h) = c
                else {
                    continue;
                };
                let Some(ui) = h.get(pools) else {
                    continue;
                };
                for layer in ui.layers.iter().filter_map(|l| l.get(pools)) {
                    let first = views.len();
                    for view in layer
                        .default_view
                        .into_iter()
                        .chain(layer.views.iter().copied())
                        .filter_map(|v| v.get(pools))
                    {
                        let Some(canvas) = view
                            .component
                            .and_then(|c| c.get(pools))
                            .and_then(|c| c.canvas)
                        else {
                            continue;
                        };
                        // The default view is usually among the views too.
                        if views[first..].iter().any(|v: &View| v.canvas == canvas) {
                            continue;
                        }
                        views.push(View {
                            layer: layer.layer_name.clone(),
                            name: view.name.clone(),
                            canvas,
                        });
                    }
                }
            }
            if !views.is_empty() {
                by_guid.insert(guid, Display { views });
            }
        }
        Self { by_guid }
    }
}

impl RecordCollection for Displays {
    type Item = Display;

    fn get(&self, guid: &Guid) -> Option<&Display> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Display)> + '_ {
        self.by_guid.iter()
    }
}
