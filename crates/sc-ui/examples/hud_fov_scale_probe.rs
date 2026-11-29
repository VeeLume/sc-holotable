//! Where three mining-HUD labels sit on the Golem's mining dashboard, in
//! dashboard pixels: the LASER RANGE and CHARGE LEVEL titles and the
//! FRACTURE MODE mode label. Their spacing on screen, divided by their
//! spacing here, is the dashboard → screen scale at a given FOV.
//!
//! LIVE 4.10, with the dashboard's `rootcontainer` scale (0.875) applied:
//! the two titles are centred at dashboard x 697.5 and 1222.5 (525 px
//! apart, symmetric about 960), y 1054.5. Golem screenshots at 2560×1440,
//! 2026-11-29: 565.9 px apart at FOV 85 (rendered vertical 60), 373.3 px
//! at FOV 116 (rendered 84), so 1.078 / 0.711 screen px per dashboard px
//! and K = scale·tan(v/2)/(H/2) = 8.64e-4 / 8.89e-4.
//!
//! GAMA Hyun (`FlightController_HeadUpDisplay_GAMA_Hyun_Mining`,
//! `rootcontainer` 0.85): the titles at x 705 / 1215 (510 apart), y 816.3.
//! Screenshots at rendered vertical FOV 60 / 63 / 84: 450 / 425 / 294.5 px
//! apart, K 7.08e-4 / 7.10e-4 / 7.22e-4. Both ships host the dashboard on
//! the same `card_Mining`, 0.1 m nearer the pilot than the projector. K
//! times the eye-to-card distance (0.606 Golem, 0.738 Hyun) is 5.24e-4 /
//! 5.22e-4 m per dashboard px: 1/1920, the canvas's design width spanning
//! the card's scale of 1 m (`sc_ui::Surface::card`, `hud_card_probe`).
//!
//! ```bash
//! cargo run -p sc-ui --release --example hud_fov_scale_probe [-- DASHBOARD_RECORD_NAME]
//! ```

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid, LocaleKey};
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
    let dashboard_name = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "FlightController_HeadUpDisplay_DRAK_Golem_Mining".into());
    // A probe's label lookup, not a join.
    let dashboard = canvases
        .iter()
        .find(|(g, _)| name(g) == dashboard_name)
        .map(|(g, _)| *g)
        .ok_or("dashboard")?;
    let text = |k: &LocaleKey| {
        data.locale
            .resolve(k.as_str())
            .unwrap_or_default()
            .to_string()
    };
    for h in canvases.hosted(&dashboard) {
        let Some(canvas) = canvases.get(&h.canvas) else {
            continue;
        };
        let Some(layout) = h.layout(&canvases) else {
            continue;
        };
        for w in &canvas.widgets {
            let Some(TextSource::Static(k)) = &w.content else {
                continue;
            };
            let lower = k.as_str().to_ascii_lowercase();
            // Labels picked by loc key: a probe's filter, not a join.
            if !["chargelevel", "range", "fracture"]
                .iter()
                .any(|k| lower.contains(k))
            {
                continue;
            }
            let at = match &layout[w.id.index()].placement {
                Placement::Solved(r) => format!(
                    "box [{:.1} {:.1} {:.1}x{:.1}] centre ({:.1}, {:.1})",
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    r.x + r.w / 2.0,
                    r.y + r.h / 2.0
                ),
                Placement::Anchored { point, pivot, size } => {
                    format!("anchored {point:?} pivot {pivot:?} size {size:?}")
                }
                Placement::Runtime => "runtime".into(),
            };
            let align = w
                .text
                .as_ref()
                .map(|t| format!("{:?}/{:?}", t.h_align.value, t.v_align.value))
                .unwrap_or_default();
            println!(
                "{:<40} {:<45} {:<28} {} {}",
                name(&h.canvas),
                w.path,
                format!("{} \"{}\"", k.as_str(), text(k)),
                align,
                at
            );
        }
    }
    Ok(())
}
