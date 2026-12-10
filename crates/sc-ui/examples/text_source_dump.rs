//! Text widgets of canvases with their style and what they say: font style
//! and its provenance, size, colour, the folded binding expression and a
//! fill colour binding. With no arguments, finds the canvases holding the
//! mining laser info panel's texts and dumps them and the mining scan
//! results, then evaluates the scan panel's instability colour for a
//! beam-off and a beam-on reading of one rock (sc-screenscan's recording
//! 2026-12-09, frames 00282 and 00429: 13.77 white, 18.60 red).
//!
//! ```bash
//! cargo run -p sc-ui --release --example text_source_dump [-- CANVAS...]
//! ```

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid};
use sc_ui::{Canvases, RecordCollection, TextExpr, TextSource, WidgetKind};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::minimal())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let db = datacore.db();
    // Record names are a probe's labels, not a join.
    let name = |g: &Guid| {
        db.record(g)
            .and_then(|r| {
                r.name()
                    .map(|n| n.rsplit('.').next().unwrap_or(n).to_string())
            })
            .unwrap_or_default()
    };
    let canvases = Canvases::build(datacore.records());
    let mut wanted: Vec<String> = std::env::args().skip(1).collect();
    if wanted.is_empty() {
        for (g, c) in canvases.iter() {
            if c.widgets.iter().any(|w| {
                [
                    "title_fracture",
                    "title_extract",
                    "MiningLaser-CurrentRange-Value",
                ]
                .contains(&w.name.as_str())
            }) {
                wanted.push(name(g));
            }
        }
        wanted.push("HUD_Base_MiningScanResultsComponent".into());
    }
    for (g, c) in canvases.iter() {
        if !wanted.contains(&name(g)) {
            continue;
        }
        println!("\n== {} (style {:?})", name(g), c.style.map(|s| name(&s)));
        for w in &c.widgets {
            if !matches!(w.kind, WidgetKind::Text | WidgetKind::TextField) {
                continue;
            }
            let t = w.text.as_ref();
            println!(
                "  {:<55} font {:?} px {:?} color {:?} tags {}\n      {:?}\n      fill {:?}",
                w.path,
                t.map(|t| (t.font_style.value.map(|f| name(&f)), &t.font_style.from)),
                t.and_then(|t| t.px.value),
                t.and_then(|t| t.color.as_ref()),
                w.style_tags.len(),
                w.content,
                w.fill
            );
        }
    }

    let scan = canvases
        .iter()
        .find(|(g, _)| name(g) == "HUD_Base_MiningScanResultsComponent")
        .map(|(_, c)| c)
        .ok_or("scan panel")?;
    let instability = scan
        .by_path("Base/ScanResults/Instability_Holder/Instability_Result")
        .ok_or("Instability_Result")?;
    let fill = instability.fill.as_ref().ok_or("no fill binding")?;
    let Some(TextSource::Bound(TextExpr::Number { input, .. })) = &instability.content else {
        return Err("Instability_Result is not a bound number".into());
    };
    // Beam off: no fracture mode. Beam on: fracturing in range with a
    // laser that raises instability by 18.60 / 13.77.
    let readings: [(&str, bool, f64); 2] =
        [("beam off", false, 1.0), ("beam on", true, 18.60 / 13.77)];
    for (label, beam, modifier) in readings {
        let vars = move |v: &str| -> Option<f64> {
            Some(match v {
                "depositinstability" | "depositinstabilityunmodified" => 13.77,
                "mineableModifierResults/instability/value" => modifier,
                "fractureMode" | "hasBeenScanned" | "shouldPredictModifiers" => {
                    f64::from(u8::from(beam))
                }
                "instabilityModAppliedDuringScan" => 0.0,
                "laserDistanceFromDeposit" => 20.0,
                "headStats/zeroDamageRange" => 60.0,
                _ => return None,
            })
        };
        println!(
            "\n{label}: shown {:?}, colour {:?}",
            input.expr.eval(&vars),
            fill.pick(&vars)
        );
    }
    Ok(())
}
