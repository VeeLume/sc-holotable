//! The flight HUD's scale: the player lens's AR stage, the same in every
//! ship.
//!
//! The flight readouts (velocity and afterburner bars, H-FUEL / Q-FUEL,
//! R-ALT / VSI, countermeasures) are not on a ship's HUD projector. They are
//! `ADV_HUD_*` canvases in `H_HUD_Vehicle_Ports`, hosted by
//! `H_HUD_Common_AR`, the `MarkerAR_BB` context of the `PlayerLens` UI graph.
//! Their `base_AR Container/base_Transform` is 200 units wide, its height
//! 0.77 of its own width, at scale 0.0065: a 1.3 × 1.0 m stage. The stage
//! sits 1 m from the eye (the projectors' `cardStageRadius`), so one stage
//! unit subtends tan θ = 0.0065.
//!
//! LIVE 4.10, screenshots 2026-11-29 at 2560×1440 (`r_DisplayInfo`, FOV
//! 60 / 63 / 84) in the GAMA Hyun, DRAK Golem, ARGO MOTH and RSI
//! Constellation Mk5 Centaurus: the R-ALT and VSI rows, 2.645 units apart
//! here, are 21–22 px apart at FOV 60 and 13.5–15 px at 84, a stage
//! distance of 1.00 ± 0.03 m in every ship. The afterburner bar sits at
//! tan θ = 0.261 right of centre in all four, whatever the eye-to-projector
//! distance. Only the vertical angle differs per seat: the R-ALT row sits
//! tan 0.062 (Hyun), 0.076 (Golem), 0.077 (MOTH), 0.093 (Constellation)
//! below centre against 0.058 from the stage, constant across FOV.
//!
//! ```bash
//! cargo run -p sc-ui --release --example hud_ar_stage_probe
//! ```

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid};
use sc_ui::{Canvases, Placement, RecordCollection, TextSource};

fn main() -> Result<(), Box<dyn std::error::Error>> {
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
    let scale = stage.frame.scale[0];
    if let Placement::Solved(r) = &layout[stage.id.index()].placement {
        println!(
            "stage {:.1} x {:.1} units at scale {scale} = {:.3} x {:.3} m",
            r.w,
            r.h,
            r.w * scale,
            r.h * scale
        );
    }
    for h in canvases.hosted(ports_guid) {
        let canvas_name = name(&h.canvas);
        if !canvas_name.starts_with("ADV_HUD") {
            continue;
        }
        println!(
            "{canvas_name:<24} units [{:.2} {:.2} {:.2}x{:.2}]",
            h.frame.x, h.frame.y, h.frame.w, h.frame.h
        );
        let (Some(canvas), Some(inner)) = (canvases.get(&h.canvas), h.layout(&canvases)) else {
            continue;
        };
        for w in &canvas.widgets {
            let Some(TextSource::Static(key)) = &w.content else {
                continue;
            };
            if let Placement::Solved(r) = &inner[w.id.index()].placement {
                println!(
                    "  {:<28} y centre {:6.2} units = tan {:+.4} from the stage centre",
                    key.as_str(),
                    r.y + r.h / 2.0,
                    (r.y + r.h / 2.0) * scale
                );
            }
        }
    }
    Ok(())
}
