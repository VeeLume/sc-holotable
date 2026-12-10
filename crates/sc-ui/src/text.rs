//! How a text widget draws its text ([`TextStyle`]) and what the text says
//! ([`TextSource`]).
//!
//! # Units
//!
//! - [`TextStyle::px`] is the widget's font size (em) in the canvas's
//!   reference pixels, as written, and is the size the text renders at.
//!   Checked against Golem captures (2026-11-28): the Drake labels match at
//!   26 px and the throttle readout at 36 px times the panel scale, with
//!   the font style's [`scale`](crate::FontStyle::scale) (0.96 for Audimat
//!   Mono) **not** applied to the em size.
//! - [`TextStyle::letter_spacing`] is in reference pixels at the element's
//!   size: Audimat Mono's `2` at 26 px matched the captures as 0.08 em.
//!   [`TextStyle::line_spacing`] is the raw value; style sheets set it in
//!   step with font size (`-9` at 32 px, `-120` at 300 px), unverified.

use sc_extract::{Guid, LocaleKey};

use crate::expr::{ColorValue, ValueExpr};
use serde::{Deserialize, Serialize};

/// Where a resolved style value came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Provenance {
    /// Written on the widget itself.
    Inline,
    /// Set by the text field's style preset ([`TextPreset`]).
    Preset,
    /// Set by a style sheet entry: the record holding the sheet and the
    /// entry's name.
    Sheet {
        /// The record (canvas or style) that holds the entry.
        record: Guid,
        /// The style entry's name, e.g. `H6`.
        entry: String,
    },
    /// Not decided by the data this crate resolves; the value is a
    /// placeholder.
    Unresolved,
}

/// A style value and where it came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Styled<T> {
    /// The value.
    pub value: T,
    /// Where it came from.
    pub from: Provenance,
}

impl<T> Styled<T> {
    /// A value written on the widget itself.
    pub fn inline(value: T) -> Self {
        Self {
            value,
            from: Provenance::Inline,
        }
    }

    /// A placeholder the data does not decide.
    pub fn unresolved(value: T) -> Self {
        Self {
            value,
            from: Provenance::Unresolved,
        }
    }
}

/// Letter case applied to the text before drawing
/// (`BB_BindingsCaseModifierType`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TextCase {
    /// As written.
    None,
    /// UPPER CASE.
    Upper,
    /// lower case.
    Lower,
    /// PascalCase.
    Pascal,
    /// camelCase.
    Camel,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// Horizontal text alignment in the widget's box (`BB_TextAlignment`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HAlign {
    /// Left edge.
    Left,
    /// Centred.
    Center,
    /// Right edge.
    Right,
    /// Justified.
    Justify,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// Vertical text alignment in the widget's box
/// (`BB_VerticalTextAlignment`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VAlign {
    /// Top edge.
    Top,
    /// Centred.
    Center,
    /// Bottom edge.
    Bottom,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// A text field's style preset (`BB_TextFieldWidgetStylePreset`). The
/// preset is resolved to a size by the text field's component canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TextPreset {
    /// Title 1 (largest).
    Title1,
    /// Title 2.
    Title2,
    /// Title 3.
    Title3,
    /// Title 4.
    Title4,
    /// Title 5.
    Title5,
    /// Heading 1.
    Heading1,
    /// Heading 2.
    Heading2,
    /// Heading 3.
    Heading3,
    /// Heading 4.
    Heading4,
    /// Heading 5.
    Heading5,
    /// Heading 6.
    Heading6,
    /// Body text.
    Body,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// How a text widget draws its text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    /// The font style record (`BuildingBlocks_FontStyle`, see
    /// [`crate::FontStyles`]).
    pub font_style: Styled<Option<Guid>>,
    /// Font size (em) in reference pixels; the rendered size (see the
    /// module docs on the font style's scale).
    pub px: Styled<Option<f32>>,
    /// Letter case applied before drawing.
    pub case: Styled<TextCase>,
    /// Horizontal alignment in the widget's box.
    pub h_align: Styled<HAlign>,
    /// Vertical alignment in the widget's box.
    pub v_align: Styled<VAlign>,
    /// Extra space between letters (raw; see the module docs for units).
    pub letter_spacing: Styled<f32>,
    /// Extra space between lines (raw; see the module docs for units).
    pub line_spacing: Styled<f32>,
    /// Whether pair kerning is applied.
    pub kerning: Styled<bool>,
    /// The text field's preset, for [`crate::WidgetKind::TextField`].
    pub preset: Option<TextPreset>,
    /// Whether the text wraps at the box's width.
    pub word_wrap: bool,
    /// Whether the box grows with the text, horizontally and vertically.
    pub auto_size: [bool; 2],
    /// The text's own colour (`color` of a text widget; the mining laser
    /// panel's titles: the style's `Bright`). A binding on the widget's
    /// fill colour ([`crate::Widget::fill`]) overrides it at runtime.
    /// `None` for text fields, whose colour is a component parameter.
    pub color: Option<ColorValue>,
}

/// What a text widget says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TextSource {
    /// Fixed text: the widget's own localization key. Resolve it with
    /// [`LocaleKey`]'s methods against the install's `LocaleMap`.
    Static(LocaleKey),
    /// Text set at runtime by a binding.
    Bound(TextExpr),
}

/// The folded binding graph behind a runtime text.
///
/// Only the layer that decides what the text looks like is modelled:
/// formatters, combines, choices and case. A numeric input is followed
/// through pass-through steps (arithmetic with a constant, clamp, round,
/// integer to number) to name its variable; anything else leaves
/// [`Operand::variable`] empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TextExpr {
    /// Free text from a runtime variable (`BindingsLocalizedVariable`,
    /// `BindingsStringVariable`), e.g. `depositname`.
    Variable {
        /// The binding path.
        binding: String,
    },
    /// A fixed localized string.
    Literal(LocaleKey),
    /// A number with a fixed format.
    Number {
        /// How it is formatted.
        format: NumberFormat,
        /// The number.
        input: Operand,
    },
    /// Parts joined in order (`BindingsOperations_LocalizationCombine`):
    /// a side with no input contributes the node's own value, e.g. a
    /// number followed by `@ea_ui_SymbolPercentage` (`%`).
    Combine {
        /// The parts, left to right.
        parts: Vec<TextExpr>,
        /// Whether a space separates them.
        with_space: bool,
    },
    /// One of several texts picked at runtime (a boolean or an integer
    /// switch).
    Choice {
        /// The candidates, `default` last when there is one.
        options: Vec<Choice>,
        /// What picks: an integer matched against [`Choice::when`], or a
        /// boolean (1 picks `when: Some(1)`, 0 `when: Some(0)`). The mining
        /// scan's mass: `depositmass < 1` picks two decimals; its
        /// difficulty: a [`ValueExpr::Classify`] of the deposit's mass over
        /// the laser's fracture power.
        selector: ValueExpr,
    },
    /// Case changed at runtime.
    Case {
        /// The case applied.
        case: TextCase,
        /// The text it applies to.
        input: Box<TextExpr>,
    },
    /// A component parameter, filled by the canvas that hosts the
    /// component.
    Parameter {
        /// The parameter's name.
        name: String,
        /// Its value when the host sets none.
        default: LocaleKey,
    },
    /// A binding node this crate does not fold.
    Opaque {
        /// The node's DCB struct name.
        type_name: String,
    },
    /// A reference the data leaves empty.
    Missing,
}

/// One candidate of a [`TextExpr::Choice`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// The integer that selects it (`None` for the default, and for the
    /// two sides of a boolean, where `Some(1)` is true and `Some(0)` false).
    pub when: Option<i64>,
    /// The text shown.
    pub text: TextExpr,
}

/// The number a formatter formats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Operand {
    /// The runtime variable it comes from, when the chain is a simple
    /// pass-through (see [`TextExpr`]).
    pub variable: Option<String>,
    /// The whole computation (the mining scan's instability: the deposit's
    /// value times the laser's modifier when that applies). Evaluate it
    /// with [`ValueExpr::eval`].
    pub expr: ValueExpr,
}

/// How a number becomes text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NumberFormat {
    /// `BindingsLocalizedFromNumber`.
    Decimal {
        /// Digits after the decimal point.
        places: u32,
        /// Minimum digits before it (leading zeros).
        zeros: u32,
        /// Whether trailing zeros after the point are kept.
        trailing_zeros: bool,
        /// Whether thousands separators are drawn (`60,000`).
        separators: bool,
    },
    /// `BindingsLocalizedFromInteger`.
    Integer {
        /// Minimum digits (leading zeros).
        zeros: i64,
        /// Whether thousands separators are drawn.
        separators: bool,
    },
    /// `BindingsLocalizedSIUnitFromNumber`: scaled to an SI prefix.
    SiUnit {
        /// Digits after the decimal point.
        places: u32,
        /// Whether thousands separators are drawn.
        separators: bool,
        /// The unit suffix, as the DCB spells it (`None`, `Meter`, …).
        unit: String,
        /// A forced prefix, as the DCB spells it (`INVALID` for automatic).
        forced_prefix: String,
    },
    /// `BindingsLocalizedCurrencyFromNumber`.
    Currency {
        /// Significant figures.
        significant_figures: u32,
        /// Digits after the decimal point.
        places: u32,
        /// Whether thousands separators are drawn.
        separators: bool,
    },
    /// `BindingsLocalizationFromDistance`: metres or kilometres.
    Distance {
        /// Digits after the decimal point.
        places: u32,
        /// Whether a space separates value and unit.
        with_space: bool,
    },
    /// `BindingsLocalizationTimeFormat`.
    Time {
        /// Whether clock formatting (`12:34`) is used.
        clock: bool,
    },
}
