//! Re-proves the manufacturer colour findings against the LIVE install:
//! every manufacturer's brand style (`buildingBlocksStyle`) with its
//! colours by role, Drake's `S_DRAK_HUD` to the digit, and the role order
//! (in every ship HUD style the contact roles read party blue and
//! aggressive red, which only fits `BB_ColorStyle` order).
//!
//! ```bash
//! cargo run -p sc-ui --release --example manufacturer_colors
//! ```

use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore, Guid};
use sc_manufacturers::Manufacturers;
use sc_ui::{ColorRole, RecordCollection, Rgba, Styles};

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

    let styles = Styles::build(datacore.records());
    let manufacturers = Manufacturers::build(datacore.records());
    println!(
        "{} styles, {} manufacturers",
        styles.len(),
        manufacturers.len()
    );

    let hex = |c: Option<Rgba>| c.map(|c| c.hex()).unwrap_or_else(|| "-".into());
    let mut rows: Vec<_> = manufacturers
        .values()
        .filter_map(|m| Some((name(&m.guid), m, styles.get(m.ui_style.as_ref()?)?)))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    println!(
        "\n{:<28} {:<6} {:<28} {:<10} {:<10} {:<10} {:<10} {:<10}",
        "manufacturer", "code", "style", "Base", "Selected", "Bright", "Background", "Accent1"
    );
    for (record, m, style) in &rows {
        println!(
            "{:<28} {:<6} {:<28} {:<10} {:<10} {:<10} {:<10} {:<10}",
            record,
            m.code,
            name(&style.guid),
            hex(style.color(ColorRole::Base)),
            hex(style.color(ColorRole::Selected)),
            hex(style.color(ColorRole::Bright)),
            hex(style.color(ColorRole::Background)),
            hex(style.color(ColorRole::Accent1)),
        );
    }

    // Drake to the digit: all 17 roles of S_DRAK_HUD.
    let drake = manufacturers
        .by_code("DRAK")
        .iter()
        .find_map(|g| manufacturers.get(g)?.ui_style)
        .and_then(|g| styles.get(&g))
        .expect("Drake's brand style");
    assert_eq!(name(&drake.guid), "S_DRAK_HUD");
    let expected = [
        "#FF9E39", "#CFD300", "#FF9E39", "#FD3326", "#F3504D", "#DE5803", "#FFFFE0", "#FF7700",
        "#140D05", "#261B0A", "#E1E1E1", "#5AB0FF", "#04B80F", "#FF7300", "#FF0000", "#E1E1E1",
        "#F3DC6E",
    ];
    let got: Vec<String> = drake.colors().map(|(_, c)| c.hex()).collect();
    assert_eq!(got, expected, "S_DRAK_HUD by role");
    println!("\nS_DRAK_HUD matches all {} roles", expected.len());

    // Role order: every ship HUD style (`S_*_HUD*`) has all 17 roles, a
    // red-dominant aggressive contact and a blue-dominant party contact.
    let mut huds = 0;
    for (_, style) in styles.iter() {
        let style_name = name(&style.guid);
        if !(style_name.starts_with("S_") && style_name.contains("_HUD")) {
            continue;
        }
        huds += 1;
        assert_eq!(style.colors().count(), ColorRole::ALL.len(), "{style_name}");
        let aggressive = style
            .color(ColorRole::ContactAggressive)
            .expect("aggressive");
        let party = style.color(ColorRole::ContactParty).expect("party");
        assert!(
            aggressive.r > aggressive.g && aggressive.r > aggressive.b,
            "{style_name}: aggressive {}",
            aggressive.hex()
        );
        assert!(
            party.b > party.r && party.b > party.g,
            "{style_name}: party {}",
            party.hex()
        );
    }
    assert!(huds >= 20, "only {huds} ship HUD styles");
    println!("{huds} ship HUD styles: contact roles in BB_ColorStyle order");

    // Codes are shared: RSI has two records with different styles.
    let rsi: Vec<String> = manufacturers
        .by_code("RSI")
        .iter()
        .filter_map(|g| manufacturers.get(g)?.ui_style)
        .map(|g| name(&g))
        .collect();
    println!("by_code(\"RSI\") styles: {rsi:?}");
    assert!(rsi.len() >= 2, "RSI shares its code: {rsi:?}");
    Ok(())
}
