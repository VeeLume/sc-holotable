//! Text field values. Raw layer: every localized-field binding of a canvas
//! (which widget field it writes and what feeds it), every text field's
//! canvas and label properties, and every display widget's radial
//! transform. Then the curated check: the mining HUD's value fields (laser
//! throttle, extraction speed, cargo SCU), which carry only the static
//! label `@ea_ui_SymbolPercentage`, must read as bound through their
//! `ParamInput0` binding; the probe fails otherwise.
//!
//! ```bash
//! cargo run -p sc-ui --release --example textfield_binding_probe [-- CANVAS...]
//! ```

use sc_extract::generated::*;
use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore};
use sc_ui::{Canvases, RecordCollection, TextSource};

/// Mining HUD value fields: (component canvas, text field name).
const VALUE_FIELDS: [(&str, &str); 3] = [
    ("HUD_Base_MiningThrottleComponent", "Percentage"),
    ("HUD_Base_ExtractionSpeedComponent", "Percentage"),
    ("HUD_Base_CargoHoldComponent", "CargoHold-AmountInSCU"),
];

fn variant(d: &impl std::fmt::Debug) -> String {
    let s = format!("{d:?}");
    s.split('(').next().unwrap_or(&s).to_string()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::standard())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let db = datacore.db();
    let store = datacore.records();
    let pools = &store.pools;
    // Record names are a probe's labels, not a join.
    let record_name = |guid: &sc_extract::Guid| {
        db.record(guid)
            .and_then(|r| {
                r.name()
                    .map(|n| n.rsplit('.').next().unwrap_or(n).to_string())
            })
            .unwrap_or_default()
    };
    let mut wanted: Vec<String> = std::env::args().skip(1).collect();
    if wanted.is_empty() {
        wanted = VALUE_FIELDS.iter().map(|(c, _)| c.to_string()).collect();
    }
    for (guid, handle) in &store.records.multi_feature.building_blocks_canvas {
        let name = record_name(guid);
        if !wanted.contains(&name) {
            continue;
        }
        let Some(c) = handle.get(pools) else { continue };
        println!("\n== {name}");
        for ptr in c.scene.iter().chain(&c.library) {
            match ptr {
                BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetTextField(h) => {
                    let Some(t) = h.get(pools) else { continue };
                    let label = t.label_properties.and_then(|l| l.get(pools));
                    println!(
                        "  textfield {:<28} canvas={:?} fit_to_parent={} sizing={} label={:?}",
                        t.name,
                        t.canvas.map(|g| g.to_string()),
                        t.fit_to_parent,
                        t.sizing_method.as_dcb_str(),
                        label.map(|l| (
                            l.show,
                            l.label.as_str().to_string(),
                            l.style.as_dcb_str().to_string(),
                            l.anchor_to_parent_x,
                            l.anchor_to_parent_y,
                            l.scale
                        )),
                    );
                    for p in &t.param_input_values {
                        println!("      param {}", variant(p));
                    }
                }
                BuildingBlocks_WidgetBasePtr::BuildingBlocks_DisplayWidget(h) => {
                    let Some(d) = h.get(pools) else { continue };
                    if let Some(r) = d.radial_transform.and_then(|r| r.get(pools))
                        && r.transform_multiplier != 0.0
                    {
                        println!(
                            "  display {:<30} radial mult={} axis={} conic={}",
                            d.name,
                            r.transform_multiplier,
                            r.curvature_axis.as_dcb_str(),
                            r.conic_slant_factor
                        );
                    }
                }
                _ => {}
            }
        }
        for op in &c.operations {
            let BuildingBlocks_NodePtr::BuildingBlocks_BindingsLocalizedField(h) = op else {
                continue;
            };
            let Some(f) = h.get(pools) else { continue };
            let target = match &f.widget {
                Some(BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetTextField(w)) => w
                    .get(pools)
                    .map_or("?".into(), |w| format!("textfield {}", w.name)),
                Some(BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetText(w)) => w
                    .get(pools)
                    .map_or("?".into(), |w| format!("text {}", w.name)),
                Some(other) => variant(other),
                None => "none".into(),
            };
            let input = match &f.input {
                Some(
                    BuildingBlocks_BindingsLocalizedBasePtr::BuildingBlocks_BindingsLocalizedComponentParameter(
                        p,
                    ),
                ) => p.get(pools).map_or("?".into(), |p| {
                    format!(
                        "component parameter {} (name {:?}, default {})",
                        p.parameter.as_dcb_str(),
                        p.name,
                        p.default_value.as_str()
                    )
                }),
                Some(other) => variant(other),
                None => "none".into(),
            };
            println!(
                "  binding {:<14} -> {:<40} input {input}",
                f.field.as_dcb_str(),
                target,
            );
        }
    }

    println!("\n== curated: mining value fields");
    let canvases = Canvases::build(store);
    let mut unbound = 0;
    for (canvas_name, field) in VALUE_FIELDS {
        let content = canvases
            .iter()
            .find(|(g, _)| record_name(g) == canvas_name)
            .and_then(|(_, c)| c.widgets.iter().find(|w| w.name == field))
            .and_then(|w| w.content.clone());
        if !matches!(content, Some(TextSource::Bound(_))) {
            unbound += 1;
        }
        println!("  {canvas_name}/{field}: {content:?}");
    }
    if unbound > 0 {
        return Err(format!("{unbound} mining value field(s) not bound").into());
    }
    Ok(())
}
