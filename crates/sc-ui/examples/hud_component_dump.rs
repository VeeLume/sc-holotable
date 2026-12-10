//! Every widget of the canvases a dashboard hosts, laid out where the
//! dashboard puts them: path, kind, solved placement in dashboard pixels,
//! curvature and text, and for a text field the box its text is laid in
//! (`TextFields::label`). Defaults to the Golem's mining dashboard and the
//! throttle and bar-switch components; pass a dashboard record name and
//! component record names to dump others.
//!
//! ```bash
//! cargo run -p sc-ui --release --example hud_component_dump [-- DASHBOARD COMPONENT...]
//! ```

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid};
use sc_ui::{Canvases, Placement, RecordCollection, TextFields, TextSource, WidgetKind};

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
    let mut args = std::env::args().skip(1);
    let dashboard_name = args
        .next()
        .unwrap_or_else(|| "FlightController_HeadUpDisplay_DRAK_Golem_Mining".into());
    let mut components: Vec<String> = args.collect();
    if components.is_empty() {
        components = vec![
            "HUD_Base_MiningThrottleComponent".into(),
            "HUD_Base_MiningBarSwitchComponent".into(),
        ];
    }
    let canvases = Canvases::build(datacore.records());
    let text_fields = TextFields::build(datacore.records());
    // Record names are a probe's labels, not a join.
    let dashboard = canvases
        .iter()
        .find(|(g, _)| name(g) == dashboard_name)
        .map(|(g, _)| *g)
        .ok_or("dashboard")?;
    for h in canvases.hosted(&dashboard) {
        if !components.contains(&name(&h.canvas)) {
            continue;
        }
        let Some(canvas) = canvases.get(&h.canvas) else {
            continue;
        };
        let Some(layout) = h.layout(&canvases) else {
            continue;
        };
        println!(
            "\n== {} frame [{:.1} {:.1} {:.1}x{:.1}] on {}",
            name(&h.canvas),
            h.frame.x,
            h.frame.y,
            h.frame.w,
            h.frame.h,
            name(&h.screen)
        );
        let show = |p: &Placement| match p {
            Placement::Solved(r) => format!("[{:.1} {:.1} {:.1}x{:.1}]", r.x, r.y, r.w, r.h),
            Placement::Anchored { point, pivot, size } => format!(
                "anchored ({:.1}, {:.1}) pivot {pivot:?} size {size:?}",
                point[0], point[1]
            ),
            Placement::Runtime => "runtime".into(),
        };
        for w in &canvas.widgets {
            let mut at = show(&layout[w.id.index()].placement);
            if matches!(w.kind, WidgetKind::TextField)
                && let Some(label) = text_fields.label(&layout[w.id.index()])
            {
                let align = w
                    .text
                    .as_ref()
                    .map(|t| (&t.h_align.value, &t.v_align.value));
                at = format!("{at} label {} align {align:?}", show(&label));
            }
            let text = match &w.content {
                Some(TextSource::Static(k)) => format!(
                    " {} \"{}\"",
                    k.as_str(),
                    data.locale.resolve(k.as_str()).unwrap_or_default()
                ),
                Some(TextSource::Bound(e)) => format!(" bound {e:?}"),
                None => String::new(),
            };
            let curve = w.curve.as_ref().map_or(String::new(), |c| {
                format!(" curve {} about {:?}", c.fraction, c.axis)
            });
            println!(
                "  {:<60} {:<22} {}{}{}",
                w.path,
                format!("{:?}", w.kind).chars().take(22).collect::<String>(),
                at,
                curve,
                text
            );
        }
    }
    Ok(())
}
