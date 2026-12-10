//! The install's active localization and font map: `g_language` from
//! `user.cfg`, the loose override when one exists (else the archive's
//! copy), and the font map that language uses. Compares the result with
//! the archive's own copy so an override shows up as a difference.
//!
//! ```bash
//! cargo run -p sc-extract --release --example active_locale [-- LANGUAGE]
//! ```

use sc_extract::{AssetSource, FontConfig, LocaleMap};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let assets = AssetSource::from_install(&install)?;
    let language = std::env::args()
        .nth(1)
        .or_else(|| install.language())
        .unwrap_or_else(|| "english".into());
    let active = LocaleMap::read(&install, &assets, &language)?;
    let shipped =
        LocaleMap::parse_any(&assets.read(&format!("Data/Localization/{language}/global.ini"))?)?;
    let differ = active
        .iter()
        .filter(|(k, v)| shipped.get(k) != Some(*v))
        .count();
    println!(
        "{language}: {} entries active, {} shipped, {differ} active entries differ from the archive",
        active.len(),
        shipped.len()
    );
    println!(
        "  @hud_mining_power_chargelevel = {:?}",
        active.resolve("@hud_mining_power_chargelevel")
    );
    let (path, fonts) = FontConfig::read(&assets, &language)?;
    println!(
        "  fonts {path}: {} maps, $Text1Bold -> {:?}",
        fonts.maps().len(),
        fonts.face("$Text1Bold")
    );
    Ok(())
}
