//! Where three mining-HUD labels sit on the Golem's mining dashboard, in
//! dashboard pixels: the LASER RANGE and CHARGE LEVEL titles and the
//! FRACTURE MODE mode label. Their spacing on screen, divided by their
//! spacing here, is the dashboard → screen scale at a given FOV.
//!
//! LIVE 4.10: the two titles are centred at dashboard x 660 and 1260
//! (600 px apart, symmetric about 960). Golem screenshots at 2560×1440,
//! 2026-11-29: 565.9 px apart at FOV 85 (stored vertical 54.5364), 373.3
//! px at FOV 116, so the scale is 0.943 and 0.622 (ratio 1.517; vertical
//! spacing agrees to 0.1 %). A card at a fixed distance would give
//! tan(58°)/tan(42.5°) = 1.747; the vertical-FOV ratio 83.98/54.54 =
//! 1.540 is closer. The dashboard centre sits 121–126 dashboard px above
//! the screen centre at both FOVs: the card's own offset, not the camera.
//!
//! GAMA Hyun (`FlightController_HeadUpDisplay_GAMA_Hyun_Mining`): the same
//! titles at x 660 / 1260 but y 855.3. Screenshots at 2560×1440,
//! 2026-11-29, rendered vertical FOV 60 / 63 / 84: 450 / 425 / 294.5 px
//! apart, scale 0.750 / 0.708 / 0.491, so K = scale·tan(v/2)/(H/2) is
//! 6.01e-4 / 6.03e-4 / 6.14e-4 against the Golem's 7.56e-4 at 60. Both
//! ships host the mining dashboard on the same 0.9 m `card_Mining` and
//! their HUD projector records differ only in render layer and ray
//! effects, so the K ratio (1.258) is the eye → card distance ratio.
//! The dashboard centre sits ~172 dashboard px above the screen centre.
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
