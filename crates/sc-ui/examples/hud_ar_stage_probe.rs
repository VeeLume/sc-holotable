//! The flight HUD on screen: the player lens's AR stage, the same in every
//! ship, projected with [`Surface::stage`].
//!
//! The flight readouts (velocity and afterburner bars, H-FUEL / Q-FUEL,
//! R-ALT / VSI, countermeasures) are not on a ship's HUD projector. They are
//! `ADV_HUD_*` canvases in `H_HUD_Vehicle_Ports`, hosted by
//! `H_HUD_Common_AR`, the `MarkerAR_BB` context of the `PlayerLens` UI graph.
//! Their `base_AR Container/base_Transform` is 200 units wide, its height
//! 0.77 of its own width, at scale 0.0065: a 1.3 × 1.0 m stage, laid out in
//! metres once the scale is applied. The stage sits 1 m from the eye (the
//! projectors' `cardStageRadius`), facing along the ship: free look turns
//! the view, not the stage. This probe projects it with free look centred.
//!
//! LIVE 4.10, screenshots 2026-11-29 at 2560×1440 (`r_DisplayInfo`, FOV
//! 60 / 63 / 84) in the GAMA Hyun, DRAK Golem, ARGO MOTH and RSI
//! Constellation Mk5 Centaurus: the R-ALT and VSI rows are 21–22 px apart at
//! FOV 60 and 13.5–15 px at 84; the afterburner bar sits at tan θ = 0.261
//! right of centre in all four, whatever the eye-to-projector distance.
//! Only the vertical angle differs per seat: the R-ALT row sits tan 0.062
//! (Hyun), 0.076 (Golem), 0.077 (MOTH), 0.093 (Constellation) below centre,
//! constant across FOV; the stage puts it at tan 0.058.
//!
//! Projected here at 2560×1440: R-ALT to VSI 21.4 px at FOV 60, 13.8 px at
//! 84. The blocks' places in the stage's flex row (`base_LayoutPolicy`:
//! OM bounds, left and right bounds, an inactive middle spacer) are decided
//! at runtime: the static row puts the speed bar at tan −0.153 and the
//! afterburner bar near +0.330.
//!
//! ```bash
//! cargo run -p sc-ui --release --example hud_ar_stage_probe [-- VERTICAL_FOV [WIDTH HEIGHT]]
//! ```

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid};
use sc_ui::{Camera, Canvases, RecordCollection, Surface, TextSource};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let fov: f32 = args.next().map_or(Ok(60.0), |a| a.parse())?;
    let width: f32 = args.next().map_or(Ok(2560.0), |a| a.parse())?;
    let height: f32 = args.next().map_or(Ok(1440.0), |a| a.parse())?;
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let db = datacore.db();
    let name = |guid: &Guid| {
        db.record(guid)
            .and_then(|r| {
                r.name()
                    .map(|n| n.rsplit('.').next().unwrap_or(n).to_string())
            })
            .unwrap_or_default()
    };
    let canvases = Canvases::build(datacore.records());
    // A probe's label lookup, not a join.
    let (ports_guid, ports) = canvases
        .iter()
        .find(|(g, _)| name(g) == "H_HUD_Vehicle_Ports")
        .ok_or("H_HUD_Vehicle_Ports")?;
    let layout = ports.layout(ports.size);
    let stage = ports
        .by_path("base_AR Container/base_Transform")
        .ok_or("base_Transform")?;
    let stage_rect = layout[stage.id.index()]
        .placement
        .rect()
        .ok_or("stage not solved")?;
    println!(
        "stage {:.3} x {:.3} m (scale {}), FOV {fov}, {width}x{height}",
        stage_rect.w, stage_rect.h, stage.frame.scale[0]
    );
    let camera = Camera::forward_view(fov, [width, height]);
    let surface = Surface::stage(&camera, stage_rect, 1.0);
    let focal = camera.focal();
    let mut rows = Vec::new();
    for h in canvases.hosted(ports_guid) {
        let canvas_name = name(&h.canvas);
        if !canvas_name.starts_with("ADV_HUD") {
            continue;
        }
        let Some(frame) = surface.project(h.frame, &camera) else {
            continue;
        };
        println!(
            "{canvas_name:<24} box [{:7.1} {:7.1} {:6.1}x{:5.1}] px",
            frame.x, frame.y, frame.w, frame.h
        );
        let (Some(canvas), Some(inner)) = (canvases.get(&h.canvas), h.layout(&canvases)) else {
            continue;
        };
        let boxes = surface.boxes(&inner, &camera);
        for w in &canvas.widgets {
            let lower = w.path.to_ascii_lowercase();
            let text = match &w.content {
                Some(TextSource::Static(key)) => Some(key.as_str().to_string()),
                _ => None,
            };
            if text.is_none() && !lower.contains("bar") && !lower.contains("fill") {
                continue;
            }
            let Some(b) = boxes[w.id.index()] else {
                continue;
            };
            let centre = [b.x + b.w / 2.0, b.y + b.h / 2.0];
            println!(
                "  {:<44} {:<26} box [{:7.1} {:7.1} {:6.1}x{:5.1}] centre tan ({:+.4}, {:+.4})",
                w.path,
                text.as_deref().unwrap_or(""),
                b.x,
                b.y,
                b.w,
                b.h,
                (centre[0] - width / 2.0) / focal,
                (centre[1] - height / 2.0) / focal
            );
            if matches!(text.as_deref(), Some("@hud_R-ALT" | "@hud_VSI")) {
                rows.push(centre[1]);
            }
        }
    }
    if let [a, b, ..] = rows[..] {
        println!("R-ALT to VSI: {:.1} px", (b - a).abs());
    }
    Ok(())
}
