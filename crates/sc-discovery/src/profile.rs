//! The player's own settings for an installation: the profile's
//! `attributes.xml`, and the language `user.cfg` selects.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::error::{Error, Result};
use crate::installation::Installation;

/// The player's settings, as the game last saved them. Read it again
/// whenever it may have changed: it is one small file.
///
/// The typed fields are the settings that decide what lands where on
/// screen; each is `None` when the file does not carry it or its value
/// does not parse. Every attribute stays readable raw through
/// [`Profile::attribute`].
///
/// ```no_run
/// let install = sc_discovery::discover_primary()?;
/// let profile = install.profile()?;
/// if let Some(fov) = profile.fov {
///     println!("vertical FOV {fov}°");
/// }
/// # Ok::<(), sc_discovery::Error>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Profile {
    /// `FOV`: the player's vertical field of view in degrees, as set on
    /// the slider. A seat may ask for more: the game renders the larger
    /// of the two, clamped to the global limits (see `sc-vehicles`'
    /// seat FOV docs).
    pub fov: Option<f32>,
    /// `Width`: the render width in pixels.
    pub width: Option<u32>,
    /// `Height`: the render height in pixels.
    pub height: Option<u32>,
    /// `AspectModifier`: raw (0 on a plain 16:9 setup).
    pub aspect_modifier: Option<f32>,
    /// `WindowMode`: raw (`1` was seen with borderless).
    pub window_mode: Option<u32>,
    /// `HeadtrackingSource`: raw; which head tracker is active.
    pub head_tracking_source: Option<u32>,
    /// `ShakeScale`: camera shake.
    pub shake_scale: Option<f32>,
    /// `GForceHeadBobScale`: head bob under g-forces.
    pub g_force_head_bob_scale: Option<f32>,
    attributes: BTreeMap<String, String>,
}

impl Profile {
    /// Any attribute of `attributes.xml` by name, raw.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    /// Every attribute of `attributes.xml`, by name.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> + '_ {
        self.attributes
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Build a profile from the text of `attributes.xml`.
    pub fn parse(attributes_xml: &str) -> Self {
        static ATTR: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"<Attr\s+name="([^"]*)"\s+value="([^"]*)""#).expect("valid regex")
        });
        let attributes: BTreeMap<String, String> = ATTR
            .captures_iter(attributes_xml)
            .map(|c| (unescape(&c[1]), unescape(&c[2])))
            .collect();
        let number = |name: &str| -> Option<f32> {
            let v = attributes.get(name)?;
            v.trim()
                .parse()
                .map_err(|_| warn!(name, value = %v, "attribute is not a number"))
                .ok()
        };
        let integer = |name: &str| -> Option<u32> {
            let v = attributes.get(name)?;
            v.trim()
                .parse()
                .map_err(|_| warn!(name, value = %v, "attribute is not an integer"))
                .ok()
        };
        Self {
            fov: number("FOV"),
            width: integer("Width"),
            height: integer("Height"),
            aspect_modifier: number("AspectModifier"),
            window_mode: integer("WindowMode"),
            head_tracking_source: integer("HeadtrackingSource"),
            shake_scale: number("ShakeScale"),
            g_force_head_bob_scale: number("GForceHeadBobScale"),
            attributes,
        }
    }
}

impl Installation {
    /// Path to the default profile's settings,
    /// `<root>/user/client/0/Profiles/default/attributes.xml`.
    pub fn profile_path(&self) -> std::path::PathBuf {
        self.root
            .join("user")
            .join("client")
            .join("0")
            .join("Profiles")
            .join("default")
            .join("attributes.xml")
    }

    /// The player's settings ([`Profile`]) from
    /// [`Installation::profile_path`].
    ///
    /// Fails with [`Error::ProfileUnreadable`] when `attributes.xml` cannot
    /// be read (a client that never started has none).
    pub fn profile(&self) -> Result<Profile> {
        let path = self.profile_path();
        let xml = read_text(&path).map_err(|source| Error::ProfileUnreadable {
            path: path.clone(),
            source,
        })?;
        Ok(Profile::parse(&xml))
    }

    /// `g_language` from [`Installation::user_cfg`]: the folder under
    /// `Data/Localization/` the game reads its text from (`english`,
    /// `german_(germany)`, …; the archive ships eleven). `None` when there
    /// is no `user.cfg` or it sets none.
    pub fn language(&self) -> Option<String> {
        cvar(&read_text(&self.user_cfg()).ok()?, "g_language")
    }
}

fn read_text(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The value of a console variable line `name = value` (last one wins).
fn cvar(cfg: &str, name: &str) -> Option<String> {
    cfg.lines()
        .rev()
        .filter_map(|line| {
            let line = line.trim();
            let (k, v) = line.split_once('=')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_string())
        })
        .find(|v| !v.is_empty())
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<Attributes Version="35">
 <Attr name="AspectModifier" value="0"/>
 <Attr name="FOV" value="63.0883"/>
 <Attr name="Height" value="1440"/>
 <Attr name="HeadtrackingSource" value="3"/>
 <Attr name="Width" value="2560"/>
 <Attr name="Odd" value="a &amp; b"/>
</Attributes>"#;

    #[test]
    fn reads_typed_and_raw_attributes() {
        let p = Profile::parse(XML);
        assert_eq!(p.fov, Some(63.0883));
        assert_eq!((p.width, p.height), (Some(2560), Some(1440)));
        assert_eq!(p.aspect_modifier, Some(0.0));
        assert_eq!(p.head_tracking_source, Some(3));
        assert_eq!(p.shake_scale, None);
        assert_eq!(p.attribute("Odd"), Some("a & b"));
        assert_eq!(p.attributes().count(), 6);
    }

    #[test]
    fn language_is_the_last_g_language() {
        let cfg = "\n; comment\ng_languageAudio = english\ng_language = english\ng_language = german_(germany)\n";
        assert_eq!(cvar(cfg, "g_language").as_deref(), Some("german_(germany)"));
        assert_eq!(cvar("r_vsync = 0", "g_language"), None);
        assert_eq!(cvar("g_language =", "g_language"), None);
    }
}
