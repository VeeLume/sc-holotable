//! The standard text field canvas (`TextFields::STANDARD_CANVAS`): every
//! widget with its raw frame, text style and layout at the canvas's own
//! size, and every binding node of its graph by type.
//!
//! ```bash
//! cargo run -p sc-ui --release --example textfield_canvas_dump
//! ```

use std::str::FromStr;

use sc_extract::generated::*;
use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid};
use sc_ui::{Canvases, RecordCollection, TextFields};

fn variant(d: &impl std::fmt::Debug) -> String {
    let s = format!("{d:?}");
    s.split('(').next().unwrap_or(&s).to_string()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let data = AssetData::extract(&assets, &AssetConfig::minimal())?;
    let datacore = Datacore::parse(&assets, &data)?;
    let store = datacore.records();
    let guid = Guid::from_str(TextFields::STANDARD_CANVAS)?;
    let canvases = Canvases::build(store);
    let canvas = canvases.get(&guid).ok_or("standard canvas")?;
    println!("size {:?}", canvas.size);
    for w in &canvas.widgets {
        println!(
            "  {:<40} {:?}\n      frame {:?}\n      flex {:?}\n      text {:?}\n      layout {:?}",
            w.path, w.kind, w.frame, w.flex, w.text, w.layout
        );
    }
    let raw = BuildingBlocks_Canvas::lookup(&store.records, &guid)
        .and_then(|h| h.get(&store.pools))
        .ok_or("raw canvas")?;
    let pools = &store.pools;
    let param = |p: &Option<String>| p.clone().unwrap_or_else(|| "-".into());
    for op in &raw.operations {
        use BuildingBlocks_NodePtr as N;
        let line = match op {
            N::BuildingBlocks_BindingsIntegerField(h) => h.get(pools).map(|f| {
                let input = match &f.input {
                    Some(BuildingBlocks_BindingsIntegerBasePtr::BuildingBlocks_BindingsIntegerComponentParameter(p)) => {
                        p.get(pools).map(|p| format!("param {} {:?} default {}", p.parameter.as_dcb_str(), p.name, p.default_value))
                    }
                    other => other.as_ref().map(variant),
                };
                format!("IntegerField {} <- {}", f.field.as_dcb_str(), param(&input))
            }),
            N::BuildingBlocks_BindingsBooleanField(h) => h.get(pools).map(|f| {
                let input = match &f.input {
                    Some(BuildingBlocks_BindingsBooleanBasePtr::BuildingBlocks_BindingsBooleanComponentParameter(p)) => {
                        p.get(pools).map(|p| format!("param {} {:?} default {}", p.parameter.as_dcb_str(), p.name, p.default_value))
                    }
                    other => other.as_ref().map(variant),
                };
                format!("BooleanField {} <- {}", f.field.as_dcb_str(), param(&input))
            }),
            N::BuildingBlocks_BindingsStringField(h) => h.get(pools).map(|f| {
                format!("StringField {} <- {}", f.field.as_dcb_str(), param(&f.input.as_ref().map(variant)))
            }),
            N::BuildingBlocks_BindingsColorField(h) => h.get(pools).map(|f| {
                format!("ColorField {} <- {}", f.field.as_dcb_str(), param(&f.input.as_ref().map(variant)))
            }),
            other => Some(variant(other)),
        };
        println!("  op {}", line.unwrap_or_default());
    }
    Ok(())
}
