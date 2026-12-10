//! Style colours: the palette of a `BuildingBlocks_Style` record, which is
//! how a brand (a manufacturer's ship screens, a shop, a mobiGlas app)
//! colours its Building Blocks UI.
//!
//! A style lists its `colorStyles` in the order of `BB_ColorStyle`: entry
//! 0 is [`ColorRole::Base`], entry 16 [`ColorRole::MissionObjectives`].
//! Every style on LIVE 4.10 has exactly those 17. The order is read from
//! the data, not seen in the game: where a style takes an entry from a
//! shared colour record, the record's name matches the role (Aegis's
//! entry 11 is `c_default_contact_party`, entry 16
//! `c_default_missionobjectives`), and in every ship style the contact
//! entries come out party blue and aggressive red. Not yet compared
//! against a screenshot.
//!
//! A ship's MFD and HUD style is its manufacturer's
//! `buildingBlocksStyle` (`sc_manufacturers::Manufacturer::ui_style`):
//! Drake's is `S_DRAK_HUD`, whose [`ColorRole::Base`] is `#FF9E39`.
//!
//! ```no_run
//! use sc_ui::{ColorRole, RecordCollection, Styles};
//!
//! # fn demo(store: &sc_extract::RecordStore, brand: &sc_extract::Guid) {
//! let styles = Styles::build(store);
//! if let Some(style) = styles.get(brand) {
//!     let base = style.color(ColorRole::Base);
//!     println!("{:?}", base.map(|c| c.hex()));
//!     for (role, color) in style.colors() {
//!         println!("{role:?} {}", color.hex());
//!     }
//! }
//! # }
//! ```

use std::collections::HashMap;

use sc_extract::generated::{
    BuildingBlocks_ColorBasePtr, BuildingBlocks_ExternalColorReference, BuildingBlocks_Style,
    RecordLookup,
};
use sc_extract::{DataPools, Guid, RecordIndex, RecordStore};
use serde::{Deserialize, Serialize};
use tracing::warn;

/// An 8-bit sRGB colour with straight alpha, as the game stores it
/// (`SRGBA8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgba {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Alpha; 255 is opaque.
    pub a: u8,
}

impl Rgba {
    /// `#RRGGBB` when opaque, `#RRGGBBAA` otherwise.
    ///
    /// ```
    /// let c = sc_ui::Rgba { r: 255, g: 158, b: 57, a: 255 };
    /// assert_eq!(c.hex(), "#FF9E39");
    /// assert_eq!(sc_ui::Rgba { a: 76, ..c }.hex(), "#FF9E394C");
    /// ```
    pub fn hex(&self) -> String {
        let Self { r, g, b, a } = *self;
        if a == 255 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
    }
}

/// What a style colour is for (`BB_ColorStyle`), in the order a style
/// lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ColorRole {
    /// The brand's main colour: text, lines, frames.
    Base,
    /// Good state.
    Positive,
    /// Warning state.
    Moderate,
    /// Danger state.
    Critical,
    /// First accent.
    Accent1,
    /// Second accent.
    Accent2,
    /// Highlighted text.
    Bright,
    /// A selected element.
    Selected,
    /// A disabled element.
    Disabled,
    /// Panel background.
    Background,
    /// A neutral contact.
    ContactNeutral,
    /// A party member.
    ContactParty,
    /// A contact with positive reputation.
    ContactPositiveRep,
    /// A contact with negative reputation.
    ContactNegativeRep,
    /// A hostile contact (DCB spelling: `ContactAgressive`).
    ContactAggressive,
    /// An unidentified contact.
    ContactUnknown,
    /// Mission objective markers.
    MissionObjectives,
}

impl ColorRole {
    /// Every role, in `BB_ColorStyle` order.
    pub const ALL: [Self; 17] = [
        Self::Base,
        Self::Positive,
        Self::Moderate,
        Self::Critical,
        Self::Accent1,
        Self::Accent2,
        Self::Bright,
        Self::Selected,
        Self::Disabled,
        Self::Background,
        Self::ContactNeutral,
        Self::ContactParty,
        Self::ContactPositiveRep,
        Self::ContactNegativeRep,
        Self::ContactAggressive,
        Self::ContactUnknown,
        Self::MissionObjectives,
    ];

    /// The role's position in `BB_ColorStyle`, which is its entry in a
    /// style's `colorStyles`.
    pub fn ordinal(self) -> usize {
        self as usize
    }

    /// The value as the DCB spells it.
    pub fn as_dcb_str(self) -> &'static str {
        match self {
            Self::Base => "Base",
            Self::Positive => "Positive",
            Self::Moderate => "Moderate",
            Self::Critical => "Critical",
            Self::Accent1 => "Accent1",
            Self::Accent2 => "Accent2",
            Self::Bright => "Bright",
            Self::Selected => "Selected",
            Self::Disabled => "Disabled",
            Self::Background => "Background",
            Self::ContactNeutral => "ContactNeutral",
            Self::ContactParty => "ContactParty",
            Self::ContactPositiveRep => "ContactPositiveRep",
            Self::ContactNegativeRep => "ContactNegativeRep",
            Self::ContactAggressive => "ContactAgressive",
            Self::ContactUnknown => "ContactUnknown",
            Self::MissionObjectives => "MissionObjectives",
        }
    }
}

/// One `BuildingBlocks_Style` record's colours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Style {
    /// The record's GUID.
    pub guid: Guid,
    /// Entry `i` is the colour of `ColorRole::ALL[i]`.
    colors: Vec<Option<Rgba>>,
}

impl Style {
    /// A style with the given colours, in [`ColorRole::ALL`] order. Extra
    /// entries are kept but unreachable.
    pub fn new(guid: Guid, colors: Vec<Option<Rgba>>) -> Self {
        Self { guid, colors }
    }

    /// The colour for `role`, with shared colour records followed. `None`
    /// when the style has no entry for it or the entry cannot be followed
    /// to a plain colour.
    pub fn color(&self, role: ColorRole) -> Option<Rgba> {
        self.colors.get(role.ordinal()).copied().flatten()
    }

    /// Every role that has a colour, in [`ColorRole::ALL`] order.
    pub fn colors(&self) -> impl Iterator<Item = (ColorRole, Rgba)> + '_ {
        ColorRole::ALL
            .into_iter()
            .filter_map(|role| Some((role, self.color(role)?)))
    }
}

/// Every `BuildingBlocks_Style` record, by GUID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Styles {
    by_guid: HashMap<Guid, Style>,
}

impl Styles {
    /// An empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read every style record.
    pub fn build(store: &RecordStore) -> Self {
        let mut styles = Self::new();
        for (&guid, &handle) in &store.records.multi_feature.building_blocks_style {
            if let Some(s) = handle.get(&store.pools) {
                styles.insert(project_one(guid, s, store));
            }
        }
        styles
    }

    /// Insert or replace a style.
    pub fn insert(&mut self, style: Style) {
        self.by_guid.insert(style.guid, style);
    }
}

impl sc_extract::RecordCollection for Styles {
    type Item = Style;

    fn get(&self, guid: &Guid) -> Option<&Style> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Style)> + '_ {
        self.by_guid.iter()
    }
}

/// Project one style record. Shared by [`Styles::build`] and
/// [`StylesBuilder`].
fn project_one(guid: Guid, s: &BuildingBlocks_Style, store: &RecordStore) -> Style {
    let (records, pools) = (&store.records, &store.pools);
    if s.color_styles.len() > ColorRole::ALL.len() {
        warn!(
            %guid,
            entries = s.color_styles.len(),
            known = ColorRole::ALL.len(),
            "style has more colours than BB_ColorStyle roles; the enum grew"
        );
    }
    let colors = s
        .color_styles
        .iter()
        .map(|c| resolve(c, records, pools))
        .collect();
    Style { guid, colors }
}

/// Follow one colour entry to a plain colour: a solid colour as written,
/// or a colour record (`BuildingBlocks_ExternalColorReference`, e.g.
/// `c_default_contact_party`) followed to its colour, its `alpha`
/// multiplied into the alpha. The factor is 1 on every reference on LIVE
/// 4.10, so how the game applies it is unverified. A role of the
/// surrounding style (`BuildingBlocks_ColorStyle`) is not followed: no
/// style's palette uses one.
pub(crate) fn resolve(
    color: &BuildingBlocks_ColorBasePtr,
    records: &RecordIndex,
    pools: &DataPools,
) -> Option<Rgba> {
    const MAX_HOPS: usize = 8;
    let mut color = color;
    let mut alpha = 1.0_f32;
    for _ in 0..MAX_HOPS {
        match color {
            BuildingBlocks_ColorBasePtr::BuildingBlocks_ColorSolid(h) => {
                let rgba = h.get(pools)?.color?.get(pools)?;
                return Some(Rgba {
                    r: byte(rgba.r),
                    g: byte(rgba.g),
                    b: byte(rgba.b),
                    a: (f32::from(byte(rgba.a)) * alpha).round().clamp(0.0, 255.0) as u8,
                });
            }
            BuildingBlocks_ColorBasePtr::BuildingBlocks_ColorRecordReference(h) => {
                let reference = h.get(pools)?;
                alpha *= reference.alpha;
                let target =
                    BuildingBlocks_ExternalColorReference::lookup(records, &reference.color?)?;
                color = target.get(pools)?.color.as_ref()?;
            }
            _ => return None,
        }
    }
    warn!("colour reference chain longer than {MAX_HOPS} hops");
    None
}

/// A DCB `Byte` field, decoded as `u32`.
fn byte(v: u32) -> u8 {
    u8::try_from(v).unwrap_or(u8::MAX)
}

/// [`sc_extract::RecordVisitor`] building [`Styles`] in a bundled walk.
#[derive(Default)]
pub struct StylesBuilder {
    inner: Styles,
}

impl sc_extract::RecordVisitor for StylesBuilder {
    type Output = Styles;

    fn interest(&self) -> sc_extract::Interest {
        sc_extract::Interest::Types(&["BuildingBlocks_Style"])
    }

    fn visit(&mut self, item: sc_extract::VisitItem<'_>) {
        let store = item.store;
        let Some(handle) = BuildingBlocks_Style::lookup(&store.records, &item.guid) else {
            return;
        };
        if let Some(s) = handle.get(&store.pools) {
            self.inner.insert(project_one(item.guid, s, store));
        }
    }

    fn finish(self) -> Styles {
        self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_extract::RecordCollection;
    use sc_extract::generated::BB_ColorStyle;

    fn rgb(r: u8, g: u8, b: u8) -> Option<Rgba> {
        Some(Rgba { r, g, b, a: 255 })
    }

    #[test]
    fn roles_are_the_generated_enum_values() {
        for role in ColorRole::ALL {
            assert!(
                !matches!(
                    BB_ColorStyle::from_dcb_str(role.as_dcb_str()),
                    BB_ColorStyle::Unrecognized(_)
                ),
                "{role:?}"
            );
        }
        for (i, role) in ColorRole::ALL.into_iter().enumerate() {
            assert_eq!(role.ordinal(), i);
        }
    }

    #[test]
    fn color_by_role() {
        let g = Guid::from_bytes([1; 16]);
        let mut colors = vec![rgb(255, 158, 57), None];
        colors.resize(17, None);
        colors[ColorRole::ContactParty.ordinal()] = rgb(90, 176, 255);
        let mut styles = Styles::new();
        styles.insert(Style::new(g, colors));
        let style = styles.get(&g).expect("inserted");
        assert_eq!(
            style.color(ColorRole::Base).map(|c| c.hex()).as_deref(),
            Some("#FF9E39")
        );
        assert_eq!(style.color(ColorRole::Positive), None);
        assert_eq!(style.color(ColorRole::MissionObjectives), None);
        let listed: Vec<_> = style.colors().map(|(r, _)| r).collect();
        assert_eq!(listed, [ColorRole::Base, ColorRole::ContactParty]);
    }

    #[test]
    fn short_style_has_no_colour_past_its_end() {
        let style = Style::new(Guid::from_bytes([2; 16]), vec![rgb(1, 2, 3)]);
        assert_eq!(style.color(ColorRole::Background), None);
        assert_eq!(style.colors().count(), 1);
    }
}
