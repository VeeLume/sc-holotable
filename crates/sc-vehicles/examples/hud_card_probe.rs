//! A ship's mining dashboard on screen, from data: the HUD projector's
//! placement, the HUD root canvas it names, the card that hosts the
//! dashboard ([`Surface::card`]) and a camera at the eye.
//!
//! The chain is typed: the projector item's `UIBuildingBlocksEntityComponentParams`
//! layers name the HUD root canvas (`H_HUD_DRAK_Golem`), a scene in metres
//! in the projector's frame (x right, y down, z away from the pilot) whose
//! `card_Mining` (0.9 × 0.9 at (−0.01, −0.05, −0.1), scale 1) hosts the
//! 1920 × 1080 mining dashboard.
//!
//! LIVE 4.10, screenshots 2026-11-29 at 2560×1440, eye from `r_DisplayInfo`
//! (rounded to 1 cm), camera looking along the ship's +y:
//!
//! | shot | LASER RANGE | CHARGE LEVEL | projected |
//! |---|---|---|---|
//! | Golem, FOV 60, eye (0, 6.61, 0.30) | (992.5, 1159.0) | (1563.5, 1159.0) | (992.9, 1148.6) / (1559.9, 1148.6) |
//! | Golem, FOV 63, same eye | (1011.5, 1129.5) | (1549.0, 1131.5) | (1009.5, 1123.8) / (1543.7, 1123.8) |
//! | Hyun, FOV 63, eye (0, 10.41, 2.51) | (1055.5, 824.5) | (1480.5, 826.0) | (1049.1, 848.2) / (1478.5, 848.2) |
//!
//! Measured are glyph-box centres of the orange (Golem) or lilac (Hyun)
//! title text. Spacing agrees to 1.1%; 1 cm of eye position is 17–20 px
//! here, and `r_DisplayInfo` rounds it to 1 cm. The Hyun's titles sit
//! 23 px higher than projected, more than that rounding explains (open).
//! The card's own 0.9 m width would put the Golem titles 510 px apart.
//!
//! ```bash
//! cargo run -p sc-vehicles --release --example hud_card_probe [-- SHIP FOV EYE_X EYE_Y EYE_Z]
//! ```

use std::collections::HashMap;

use sc_extract::generated::DataForgeComponentParamsPtr;
use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid, RecordCollection};
use sc_items::Items;
use sc_items_visuals::Visuals;
use sc_ui::{Camera, Canvases, Surface, TextSource, WidgetKind};
use sc_vehicles::{GeometryPaths, HullGeometry, PortContainers, Vehicles};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let ship_name = args.next().unwrap_or_else(|| "DRAK_Golem".into());
    let fov: f32 = args.next().map_or(Ok(60.0), |a| a.parse())?;
    let eye: Vec<f32> = args.map(|a| a.parse()).collect::<Result<_, _>>()?;
    let eye: [f32; 3] = match eye[..] {
        [x, y, z] => [x, y, z],
        _ => [0.0, 6.61, 0.30], // the Golem's r_DisplayInfo eye at FOV 60
    };

    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let items = Items::build(datacore.records());
    let containers = PortContainers::build(&datacore, &assets);
    let vehicles = Vehicles::build(&datacore, &items, &containers, &assets);
    let visuals = Visuals::build(&datacore, &items);
    let paths = GeometryPaths::build(&datacore);
    let canvases = Canvases::build(datacore.records());
    let store = datacore.records();
    let names: HashMap<Guid, String> = datacore
        .db()
        .all_records()
        .filter_map(|r| Some((r.id(), r.name()?.rsplit('.').next()?.to_string())))
        .collect();
    let name = |g: &Guid| names.get(g).cloned().unwrap_or_default();
    // A probe's label lookup, not a join.
    let (_, ship) = vehicles
        .iter()
        .find(|(g, _)| name(g) == ship_name)
        .ok_or("no ship")?;
    let hull = HullGeometry::read(&assets, ship, &ship.stock, &vehicles, &visuals, &paths)
        .ok_or("no hull")?;
    let camera = Camera {
        position: eye,
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
        forward: [0.0, 1.0, 0.0],
        vertical_fov: fov,
        viewport: [2560.0, 1440.0],
    };
    println!("{ship_name}: eye {eye:?}, FOV {fov}, 2560x1440");

    for p in &hull.placements {
        // The HUD root canvases the item's Building Blocks layers name.
        let Some(ecd) = store
            .records
            .multi_feature
            .entity_class_definition
            .get(&p.item)
            .and_then(|h| h.get(&store.pools))
        else {
            continue;
        };
        let mut roots: Vec<Guid> = ecd
            .components
            .iter()
            .filter_map(|c| match c {
                DataForgeComponentParamsPtr::UIBuildingBlocksEntityComponentParams(h) => {
                    h.get(&store.pools)
                }
                _ => None,
            })
            .flat_map(|ui| ui.layers.iter().filter_map(|l| l.get(&store.pools)))
            .flat_map(|l| l.default_view.into_iter().chain(l.views.iter().copied()))
            .filter_map(|v| v.get(&store.pools)?.component?.get(&store.pools)?.canvas)
            .collect();
        // A layer's default view is also among its views.
        let mut seen = std::collections::HashSet::new();
        roots.retain(|g| seen.insert(*g));
        for root_guid in roots {
            let Some(root) = canvases.get(&root_guid) else {
                continue;
            };
            let root_layout = root.layout(root.size);
            for h in canvases.hosted(&root_guid) {
                // A canvas drawn into one of the root's cards.
                let Some(&(host_canvas, host_widget)) = h.via.last() else {
                    continue;
                };
                if host_canvas != root_guid || h.screen != h.canvas {
                    continue;
                }
                let Some(card) = root
                    .ancestors(host_widget)
                    .find(|a| matches!(a.kind, WidgetKind::Card))
                else {
                    continue;
                };
                let Some(surface) = Surface::card(
                    &p.transform,
                    card,
                    &root_layout[card.id.index()],
                    h.layout_size,
                ) else {
                    continue;
                };
                println!(
                    "{} on {} > {} ({}, z {})",
                    p.path,
                    name(&root_guid),
                    card.path,
                    name(&h.canvas),
                    card.frame.z
                );
                // The canvases drawn on that card's screen, the titles in them.
                for inner in canvases.hosted(&h.canvas).into_iter().chain([h.clone()]) {
                    let (Some(canvas), Some(layout)) =
                        (canvases.get(&inner.canvas), inner.layout(&canvases))
                    else {
                        continue;
                    };
                    let boxes = surface.boxes(&layout, &camera);
                    for w in &canvas.widgets {
                        let Some(TextSource::Static(key)) = &w.content else {
                            continue;
                        };
                        let lower = key.as_str().to_ascii_lowercase();
                        if !lower.ends_with("_laserrange") && !lower.ends_with("_chargelevel") {
                            continue;
                        }
                        // Titles hang from their centre: project the anchor.
                        let at = match &layout[w.id.index()].placement {
                            sc_ui::Placement::Anchored { point, .. } => surface
                                .project(sc_ui::Rect::new(point[0], point[1], 0.0, 0.0), &camera)
                                .map(|r| format!("centre ({:.1}, {:.1})", r.x, r.y)),
                            _ => boxes[w.id.index()].map(|r| {
                                format!("box [{:.1} {:.1} {:.1}x{:.1}]", r.x, r.y, r.w, r.h)
                            }),
                        };
                        if let Some(at) = at {
                            println!("  {:<36} {:<40} {at}", name(&inner.canvas), key.as_str());
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
