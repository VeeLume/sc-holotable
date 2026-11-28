//! Font styles: `BuildingBlocks_FontStyle` records, which a text widget
//! names to pick its font.

use std::collections::HashMap;

use sc_extract::generated::{BuildingBlocks_FontStyle, RecordLookup};
use sc_extract::{Guid, RecordStore};
use serde::{Deserialize, Serialize};

/// One font style record. All values are raw; whether the Flash renderer
/// applies the margin modifiers and `image_size` is unverified.
///
/// Resolve [`FontStyle::alias`] to a face name with
/// [`sc_extract::FontConfig::face`] (`$Text1Bold` → `Blender Pro Bold`),
/// then find the face in the font movie
/// ([`sc_extract::FontConfig::MOVIE_PATH`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontStyle {
    /// The record's GUID.
    pub guid: Guid,
    /// The Scaleform font alias (`font`), e.g. `$Text1Bold`.
    pub alias: String,
    /// `paintFile`, a `.slug` path. Not shipped in the install as of
    /// 4.10; kept as written.
    pub paint_file: String,
    /// `isBold`.
    pub bold: bool,
    /// `scaleModifier`, raw. It does **not** shrink the em size: Golem
    /// captures match Audimat Mono (0.96) at the widget's unscaled size.
    /// What it scales instead is unknown.
    pub scale: f32,
    /// `leadingModifier`.
    pub leading: f32,
    /// `topMarginModifier`.
    pub top_margin: f32,
    /// `leftMarginModifier`.
    pub left_margin: f32,
    /// `imageSizePercent`.
    pub image_size: f32,
}

/// Every `BuildingBlocks_FontStyle` record, by GUID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FontStyles {
    by_guid: HashMap<Guid, FontStyle>,
}

impl FontStyles {
    /// An empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read every font style record.
    pub fn build(store: &RecordStore) -> Self {
        let mut styles = Self::new();
        for (&guid, &handle) in &store.records.multi_feature.building_blocks_font_style {
            if let Some(f) = handle.get(&store.pools) {
                styles.insert(project_one(guid, f));
            }
        }
        styles
    }

    /// Insert or replace a font style.
    pub fn insert(&mut self, style: FontStyle) {
        self.by_guid.insert(style.guid, style);
    }
}

impl sc_extract::RecordCollection for FontStyles {
    type Item = FontStyle;

    fn get(&self, guid: &Guid) -> Option<&FontStyle> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &FontStyle)> + '_ {
        self.by_guid.iter()
    }
}

fn project_one(guid: Guid, f: &BuildingBlocks_FontStyle) -> FontStyle {
    FontStyle {
        guid,
        alias: f.font.clone(),
        paint_file: f.paint_file.clone(),
        bold: f.is_bold,
        scale: f.scale_modifier,
        leading: f.leading_modifier,
        top_margin: f.top_margin_modifier,
        left_margin: f.left_margin_modifier,
        image_size: f.image_size_percent,
    }
}

/// [`sc_extract::RecordVisitor`] building [`FontStyles`] in a bundled walk.
#[derive(Default)]
pub struct FontStylesBuilder {
    inner: FontStyles,
}

impl sc_extract::RecordVisitor for FontStylesBuilder {
    type Output = FontStyles;

    fn interest(&self) -> sc_extract::Interest {
        sc_extract::Interest::Types(&["BuildingBlocks_FontStyle"])
    }

    fn visit(&mut self, item: sc_extract::VisitItem<'_>) {
        let store = item.store;
        let Some(handle) = BuildingBlocks_FontStyle::lookup(&store.records, &item.guid) else {
            return;
        };
        if let Some(f) = handle.get(&store.pools) {
            self.inner.insert(project_one(item.guid, f));
        }
    }

    fn finish(self) -> FontStyles {
        self.inner
    }
}
