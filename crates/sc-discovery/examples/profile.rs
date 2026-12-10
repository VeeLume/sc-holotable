//! The primary install's player settings: the typed fields of
//! `attributes.xml` and the language `user.cfg` selects.
//!
//! ```bash
//! cargo run -p sc-discovery --example profile
//! ```

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let install = sc_discovery::discover_primary()?;
    let profile = install.profile()?;
    println!("{}", install.profile_path().display());
    println!(
        "FOV {:?}  size {:?}x{:?}  aspect modifier {:?}  window mode {:?}",
        profile.fov, profile.width, profile.height, profile.aspect_modifier, profile.window_mode
    );
    println!(
        "head tracking source {:?}  shake {:?}  g-force bob {:?}  language {:?}",
        profile.head_tracking_source,
        profile.shake_scale,
        profile.g_force_head_bob_scale,
        install.language()
    );
    println!("{} attributes", profile.attributes().count());
    Ok(())
}
