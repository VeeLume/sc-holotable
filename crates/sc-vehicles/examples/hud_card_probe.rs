//! A ship's mining dashboard on screen, from data: the HUD projector's
//! placement, the HUD root canvas it names, the card that hosts the
//! dashboard ([`Surface::hosted_card`]) and a camera at the eye.
//!
//! The chain is typed: [`Displays`] reads the projector item's
//! `UIBuildingBlocksEntityComponentParams` layers, which name the HUD root
//! canvas (`H_HUD_DRAK_Golem`), a scene in metres
//! in the projector's frame (x right, y down, z away from the pilot) whose
//! `card_Mining` (0.9 × 0.9 at (−0.01, −0.05, −0.1), scale 1) hosts the
//! 1920 × 1080 mining dashboard.
//!
//! LIVE 4.10, screenshots 2026-11-29 at 2560×1440, eye from `r_DisplayInfo`
//! (rounded to 1 cm), the view along the pilot seat's sit frame
//! ([`Camera::along`]: level in the Golem, 0.96° nose-down in the Hyun):
//!
//! | shot | LASER RANGE | CHARGE LEVEL | projected |
//! |---|---|---|---|
//! | Golem, FOV 60, eye (0, 6.61, 0.30) | (992.5, 1159.0) | (1563.5, 1159.0) | (992.9, 1148.6) / (1559.9, 1148.6) |
//! | Golem, FOV 63, same eye | (1011.5, 1129.5) | (1549.0, 1131.5) | (1009.5, 1123.8) / (1543.7, 1123.8) |
//! | Hyun, FOV 60, eye (0, 10.40, 2.51) | (1042.0, 827.0) | (1492.0, 828.5) | (1038.6, 833.2) / (1487.5, 833.2) |
//! | Hyun, FOV 63, eye (0, 10.41, 2.51) | (1055.5, 824.5) | (1480.5, 826.0) | (1049.5, 828.4) / (1478.2, 828.4) |
//! | Hyun, FOV 84, eye (0, 10.42, 2.51) | (1120.0, 790.0) | (1415.5, 790.0) | (1120.9, 795.0) / (1416.7, 795.0) |
//!
//! Measured are glyph-box centres of the orange (Golem) or lilac (Hyun)
//! title text. Spacing agrees to 1.1%, positions to 2–10 px; 1 cm of eye
//! position is 16–20 px here, and `r_DisplayInfo` rounds it to 1 cm. A
//! level view would put the Hyun's titles 20–25 px lower. The card's own
//! 0.9 m width would put the Golem titles 510 px apart.
//!
//! Without an eye on the command line the eye is the data's
//! ([`Pilot::eye`], female body, at the FOV): it sits 2–3 cm ahead of
//! `r_DisplayInfo`'s, so the titles come out 2.6–4.3% wider apart (Golem
//! FOV 60: 592 px against 571; Hyun 63: 437 against 425) and up to 12 px
//! off at the card's edges.
//!
//! ```bash
//! cargo run -p sc-vehicles --release --example hud_card_probe [-- SHIP FOV [EYE_X EYE_Y EYE_Z]]
//! ```

use std::collections::HashMap;

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid, RecordCollection};
use sc_items::Items;
use sc_items_visuals::Visuals;
use sc_ui::{Camera, Canvases, Placement, Rect, Surface, TextSource};
use sc_vehicles::{Body, Displays, GeometryPaths, HullGeometry, Pilot, PortContainers, Vehicles};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let ship_name = args.next().unwrap_or_else(|| "DRAK_Golem".into());
    let fov: f32 = args.next().map_or(Ok(60.0), |a| a.parse())?;
    // An eye given on the command line (r_DisplayInfo) replaces the data's.
    let measured_eye: Vec<f32> = args.map(|a| a.parse()).collect::<Result<_, _>>()?;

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
    // The pilot's view looks along the pilot seat's sit frame. The seat is
    // picked by its port name: a probe's label, not a join.
    let seat = hull
        .placements
        .iter()
        .find(|p| p.sit.is_some() && p.path.to_ascii_lowercase().contains("seat_pilot"))
        .ok_or("no pilot seat")?;
    let sit = seat.sit.ok_or("no sit frame")?;
    let eye = match measured_eye[..] {
        [x, y, z] => [x, y, z],
        _ => {
            let pilot = Pilot::read(&assets, Body::Female).ok_or("no pilot skeleton")?;
            pilot
                .eye(&assets, seat, &visuals)
                .ok_or("no eye for the pilot seat")?
                .at_fov(fov)
        }
    };
    let camera = Camera::along(&sit, eye, fov, [2560.0, 1440.0]);
    println!(
        "{}: forward [{:.4} {:.4} {:.4}]",
        seat.path, camera.forward[0], camera.forward[1], camera.forward[2]
    );
    println!("{ship_name}: eye {eye:?}, FOV {fov}, 2560x1440");

    let displays = Displays::build(&datacore);
    for p in &hull.placements {
        // The canvases the item displays: a HUD projector names its root.
        for view in displays.get(&p.item).map_or(&[][..], |d| &d.views) {
            for h in canvases.hosted(&view.canvas) {
                // A canvas drawn into one of the root's cards.
                let Some(surface) = Surface::hosted_card(&canvases, &h, &p.transform) else {
                    continue;
                };
                println!("{} on {} > {}", p.path, name(&view.canvas), name(&h.canvas));
                // The canvases on that card's screen and their titles.
                let on_card = canvases
                    .hosted(&h.canvas)
                    .into_iter()
                    .chain([h.clone()])
                    .filter(|inner| inner.screen == h.canvas);
                for inner in on_card {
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
                            Placement::Anchored { point, .. } => surface
                                .project(Rect::new(point[0], point[1], 0.0, 0.0), &camera)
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
