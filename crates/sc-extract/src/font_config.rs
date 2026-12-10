//! The UI font map: `FontConfig.xml`, which names the font face behind each
//! Scaleform font alias.
//!
//! Building Blocks text names its font through a `BuildingBlocks_FontStyle`
//! record, whose `font` field is an alias such as `$Text1Bold`.
//! `FontConfig.xml` maps that alias to the face name the glyphs are stored
//! under in the font movie (`fonts_en.gfx`, Scaleform `DefineFont3` tags):
//!
//! ```xml
//! <FontMap fontFlag="Normal" fontName="Blender Pro Bold" ASLinkage="$Text1Bold"/>
//! ```
//!
//! English ships one map and one movie under `Data/UI/fonts/Shared/`; the
//! Chinese, Japanese and Korean localizations ship their own pair under
//! `Data/Localization/<language>/UI/fonts/Shared/`
//! ([`FontConfig::localized_path`], [`FontConfig::localized_movie_path`]).
//! The font movie itself is read as bytes through
//! [`AssetSource`](crate::AssetSource) and parsed by the consumer; this
//! module only resolves names.
//!
//! ```no_run
//! # fn main() -> sc_extract::Result<()> {
//! let install = sc_discovery::discover_primary().expect("an install");
//! let assets = sc_extract::AssetSource::from_install(&install)?;
//! let fonts = sc_extract::FontConfig::parse(&assets.read(sc_extract::FontConfig::PATH)?)?;
//! assert_eq!(fonts.face("$Text1Bold"), Some("Blender Pro Bold"));
//! let movie = assets.read(sc_extract::FontConfig::MOVIE_PATH)?;
//! # let _ = movie;
//! # Ok(())
//! # }
//! ```

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::object_container;

/// One `<FontMap>` entry: a Scaleform alias and the face it links to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontMap {
    /// The alias text names its font by (`ASLinkage`), e.g. `$Text1Bold`.
    /// The map also links every face to itself (`Blender Pro Bold` →
    /// `Blender Pro Bold`), so a face name resolves too.
    pub alias: String,
    /// The face name in the font movie (`fontName`), e.g. `Blender Pro Bold`.
    pub face: String,
    /// The `fontFlag` attribute as written (`Normal` in every shipped entry).
    pub flag: String,
}

/// The parsed `FontConfig.xml`: alias → face, in document order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontConfig {
    maps: Vec<FontMap>,
}

impl FontConfig {
    /// In-archive path of the English (default) font map.
    pub const PATH: &'static str = "Data/UI/fonts/Shared/FontConfig.xml";
    /// In-archive path of the English (default) font movie the map's faces
    /// live in.
    pub const MOVIE_PATH: &'static str = "Data/UI/fonts/Shared/fonts_en.gfx";

    /// In-archive path of a localization's own font map, e.g. for
    /// `chinese_(simplified)`. Only CJK localizations ship one; for any
    /// other language use [`FontConfig::PATH`].
    pub fn localized_path(language: &str) -> String {
        format!("Data/Localization/{language}/UI/fonts/Shared/FontConfig.xml")
    }

    /// In-archive path of a localization's own font movie (see
    /// [`FontConfig::localized_path`]).
    pub fn localized_movie_path(language: &str) -> String {
        format!("Data/Localization/{language}/UI/fonts/Shared/fonts_en.gfx")
    }

    /// Parse a `FontConfig.xml` (plain XML or CryXmlB).
    ///
    /// Fails with [`Error::FontConfig`] when the document's root is not
    /// `<FontConfig>`. Entries missing either attribute are skipped.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let root = object_container::decode(bytes)?
            .ok_or_else(|| Error::FontConfig("empty document".into()))?;
        if root.tag != "FontConfig" {
            return Err(Error::FontConfig(format!(
                "root is <{}>, expected <FontConfig>",
                root.tag
            )));
        }
        let maps = root
            .children_named("FontMap")
            .filter_map(|m| {
                Some(FontMap {
                    alias: m.attr("ASLinkage")?.to_string(),
                    face: m.attr("fontName")?.to_string(),
                    flag: m.attr("fontFlag").unwrap_or_default().to_string(),
                })
            })
            .collect();
        Ok(Self { maps })
    }

    /// The font map the game uses in `language` (a folder under
    /// `Data/Localization/`): the localization's own
    /// ([`FontConfig::localized_path`]) when the archive ships one, else
    /// the shared [`FontConfig::PATH`]. Returns the in-archive path read
    /// with the map; its movie is the matching
    /// [`FontConfig::localized_movie_path`] or [`FontConfig::MOVIE_PATH`].
    ///
    /// ```no_run
    /// # use sc_extract::{AssetSource, FontConfig};
    /// let install = sc_discovery::discover_primary()?;
    /// let assets = AssetSource::from_install(&install)?;
    /// let (path, fonts) = FontConfig::read(&assets, "japanese_(japan)")?;
    /// println!("{path}: {:?}", fonts.face("$Text1Bold"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn read(assets: &crate::AssetSource, language: &str) -> Result<(String, Self)> {
        let own = Self::localized_path(language);
        if let Some(bytes) = assets.try_read(&own)? {
            return Ok((own, Self::parse(&bytes)?));
        }
        Ok((
            Self::PATH.to_string(),
            Self::parse(&assets.read(Self::PATH)?)?,
        ))
    }

    /// The face an alias links to: `$Text1Bold` → `Blender Pro Bold`.
    /// The first entry wins when an alias is listed twice.
    pub fn face(&self, alias: &str) -> Option<&str> {
        self.maps
            .iter()
            .find(|m| m.alias == alias)
            .map(|m| m.face.as_str())
    }

    /// Every entry in document order.
    pub fn maps(&self) -> &[FontMap] {
        &self.maps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<FontConfig>
  <FontMap fontFlag="Normal" fontName="Audimat Mono" ASLinkage="$Low-Reg"/>
  <FontMap fontFlag="Normal" fontName="Blender Pro Bold" ASLinkage="$Text1Bold"/>
  <FontMap fontFlag="Normal" fontName="Blender Pro Bold" ASLinkage="Blender Pro Bold"/>
  <FontMap fontFlag="Normal" ASLinkage="$Broken"/>
</FontConfig>"#;

    #[test]
    fn resolves_aliases_and_faces() {
        let fonts = FontConfig::parse(XML.as_bytes()).unwrap();
        assert_eq!(fonts.face("$Text1Bold"), Some("Blender Pro Bold"));
        assert_eq!(fonts.face("$Low-Reg"), Some("Audimat Mono"));
        assert_eq!(fonts.face("Blender Pro Bold"), Some("Blender Pro Bold"));
        assert_eq!(fonts.face("$Broken"), None);
        assert_eq!(fonts.maps().len(), 3);
    }

    #[test]
    fn rejects_other_documents() {
        let err = FontConfig::parse(b"<Other/>").unwrap_err();
        assert!(matches!(err, Error::FontConfig(_)));
    }

    #[test]
    fn localized_paths() {
        assert_eq!(
            FontConfig::localized_path("japanese_(japan)"),
            "Data/Localization/japanese_(japan)/UI/fonts/Shared/FontConfig.xml"
        );
    }
}
