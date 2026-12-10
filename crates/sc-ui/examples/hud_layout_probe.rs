//! Re-proves the HUD-layout findings against the LIVE install: the mining
//! scan panel's rows, fonts and number formats, the Golem's HUD chain down
//! to the scan panel, the throttle readout's preset and the scan
//! signature readout (pin icon + thousands separators).
//!
//! The scan panel's rows reproduce Starlume's hand-measured bands (Golem,
//! 2560x1440, 2026-10) with one fitted scale s ~ 0.875: holder pitch 32 →
//! 28 measured, list pitch 25 → 22.3 measured, entries 19 px → 17 px fitted.
//!
//! ```bash
//! cargo run -p sc-ui --release --example hud_layout_probe
//! ```

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, FontConfig, Guid};
use sc_manufacturers::Manufacturers;
use sc_ui::{
    Canvas, Canvases, FontStyles, Layout, Placement, RecordCollection, TextExpr, TextFields,
    TextSource, TextStyle, Widget, WidgetKind,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    println!("{} v{}", install.channel, install.short_version());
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
    let fonts = FontStyles::build(datacore.records());
    let font_config = FontConfig::parse(&assets.read(FontConfig::PATH)?)?;
    println!(
        "{} canvases, {} font styles, {} font maps",
        canvases.len(),
        fonts.len(),
        font_config.maps().len()
    );
    // Text fields draw under their ship's brand: the manufacturer's
    // Building Blocks style (Drake for the Golem).
    let text_fields = TextFields::build(datacore.records());
    let manufacturers = Manufacturers::build(datacore.records());
    let brand = manufacturers
        .by_code("DRAK")
        .iter()
        .find_map(|g| manufacturers.get(g)?.ui_style);
    println!(
        "text field presets: {} brands; Drake's brand {:?} = {}",
        text_fields.brands().count(),
        brand,
        brand.map(|b| name(&b)).unwrap_or_default()
    );
    let resolved = |w: &Widget| -> Option<TextStyle> {
        w.text
            .as_ref()
            .map(|s| text_fields.resolve(s, brand.as_ref()))
    };
    // Canvases are found by record name here: a probe's labels, not a join.
    let by_name = |n: &str| {
        canvases
            .iter()
            .find(|(g, _)| name(g) == n)
            .map(|(_, c)| c)
            .ok_or_else(|| format!("canvas {n}"))
    };
    let face = |w: &Widget| {
        let style = resolved(w)?;
        let font = fonts.get(&style.font_style.value?)?;
        Some(format!(
            "{} = {} x{}",
            font.alias,
            font_config.face(&font.alias).unwrap_or("?"),
            font.scale
        ))
    };
    let label = |k: &sc_extract::LocaleKey| {
        data.locale.resolve(k.as_str()).map_or_else(
            || k.as_str().to_string(),
            |t| format!("{} \"{t}\"", k.as_str()),
        )
    };
    let describe = |w: &Widget| match &w.content {
        Some(TextSource::Static(k)) => format!("static {}", label(k)),
        Some(TextSource::Bound(e)) => format!("bound {}", expr(e, &label)),
        None => String::new(),
    };
    let dump = |c: &Canvas, only_text: bool| {
        for w in &c.widgets {
            let text = matches!(w.kind, WidgetKind::Text | WidgetKind::TextField);
            if only_text && !text {
                continue;
            }
            let style = resolved(w).map(|s| {
                format!(
                    "px {:?} ({}) case {:?} {:?}/{:?} ls {} kern {} preset {:?}",
                    s.px.value,
                    match &s.px.from {
                        sc_ui::Provenance::Sheet { record, entry } =>
                            format!("sheet {} {entry}", name(record)),
                        other => format!("{other:?}"),
                    },
                    s.case.value,
                    s.h_align.value,
                    s.v_align.value,
                    s.letter_spacing.value,
                    s.kerning.value,
                    s.preset
                )
            });
            println!(
                "  {:<55} {}\n      {} {} {}",
                w.path,
                layout(&w.layout),
                style.unwrap_or_default(),
                face(w).unwrap_or_default(),
                describe(w)
            );
        }
    };

    // 1. The scan panel.
    let scan = by_name("HUD_Base_MiningScanResultsComponent")?;
    println!("\n== scan panel {} size {:?}", scan.guid, scan.size);
    dump(scan, true);
    let row = |p: &str| {
        scan.by_path(p)
            .and_then(|w| w.layout.placement.rect())
            .map(|r| r.y)
    };
    if let (Some(mass), Some(res), Some(inst)) = (
        row("Base/ScanResults/Mass_Holder"),
        row("Base/ScanResults/Resistance_Holder"),
        row("Base/ScanResults/Instability_Holder"),
    ) {
        let pitch = res - mass;
        println!(
            "  holder pitch {pitch} / {} → s = 28 / {pitch} = {:.3} (Starlume measured 28)",
            inst - res,
            28.0 / pitch
        );
    }
    if let Some(item) = scan
        .widgets
        .iter()
        .find(|w| w.layout.repeat.is_some() && w.parent.is_none())
        && let (Some(a), Some(b)) = (
            item.layout.instance(0).rect(),
            item.layout.instance(1).rect(),
        )
    {
        println!(
            "  list pitch {} → x0.875 = {:.1} (Starlume measured 22.3)",
            b.y - a.y,
            (b.y - a.y) * 0.875
        );
    }

    // 2. The Golem's HUD down to the scan panel.
    let golem = by_name("H_HUD_DRAK_Golem")?;
    println!("\n== hosted in H_HUD_DRAK_Golem");
    for h in canvases.hosted(&golem.guid) {
        let mining = name(&h.canvas).to_ascii_lowercase().contains("mining");
        if mining || h.via.len() <= 1 {
            println!(
                "  {:<45} on {:<45} frame {:?} at {:?}",
                name(&h.canvas),
                name(&h.screen),
                h.frame,
                h.layout_size
            );
        }
        if h.canvas == scan.guid
            && let Some(layout) = h.layout(&canvases)
        {
            for w in &scan.widgets {
                if w.path.ends_with("Mass_Result") || w.path == "Base" {
                    println!("    {} → {}", w.path, self::layout(&layout[w.id.index()]));
                }
            }
        }
    }

    // 3. The throttle readout (text field, preset size).
    let throttle = by_name("HUD_Base_MiningThrottleComponent")?;
    println!("\n== throttle {}", throttle.guid);
    dump(throttle, true);

    // 4. The scan signature readout.
    let pings = by_name("HC_HUD_Scanning_PingSigs")?;
    println!("\n== ping signatures {}", pings.guid);
    dump(pings, false);
    Ok(())
}

fn layout(l: &Layout) -> String {
    let at = match &l.placement {
        Placement::Solved(r) => format!("[{:.1} {:.1} {:.1}x{:.1}]", r.x, r.y, r.w, r.h),
        Placement::Anchored { point, pivot, size } => {
            format!("anchored {point:?} pivot {pivot:?} size {size:?}")
        }
        Placement::Runtime => "runtime".into(),
    };
    match &l.repeat {
        Some(r) => format!(
            "{at} repeated step {:?} per_line {:?} line {:?}",
            r.step, r.per_line, r.line_step
        ),
        None => at,
    }
}

fn expr(e: &TextExpr, label: &dyn Fn(&sc_extract::LocaleKey) -> String) -> String {
    match e {
        TextExpr::Variable { binding } => format!("${binding}"),
        TextExpr::Literal(k) => label(k),
        TextExpr::Number { format, input } => {
            format!("{format:?}(${})", input.variable.as_deref().unwrap_or("?"))
        }
        TextExpr::Combine { parts, with_space } => {
            let sep = if *with_space { " + ' ' + " } else { " + " };
            parts
                .iter()
                .map(|p| expr(p, label))
                .collect::<Vec<_>>()
                .join(sep)
        }
        TextExpr::Choice { options, .. } => format!(
            "one of [{}]",
            options
                .iter()
                .map(|c| format!("{:?}: {}", c.when, expr(&c.text, label)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TextExpr::Case { case, input } => format!("{case:?}({})", expr(input, label)),
        TextExpr::Parameter { name, default } => format!("param {name} = {}", label(default)),
        TextExpr::Opaque { type_name } => format!("<{type_name}>"),
        TextExpr::Missing => "<missing>".into(),
    }
}
