//! Text field presets: how a [`TextPreset`] becomes a font, a size and
//! spacing, by default and per brand.
//!
//! A text field ([`crate::WidgetKind::TextField`]) draws its text through a
//! component canvas. With no canvas of its own it uses the client's
//! standard one, `TextFieldWidgetStandard`, which:
//!
//! 1. turns the preset into a style tag on its text (a
//!    `BindingsTagFromIntegerSwitch` over the preset's position in
//!    `BB_TextFieldWidgetStylePreset`: `0` → the T1 tag, …),
//! 2. styles that tag in its `defaultStyles` (`H4`: Blender Pro Medium,
//!    32 px, line spacing −9),
//! 3. and overrides those per brand in its `brandStyles`, keyed by a
//!    `BuildingBlocks_Style` record. A ship's brand is its manufacturer's
//!    `buildingBlocksStyle` (`SCItemManufacturer`): Drake's is `S_DRAK_HUD`,
//!    whose `H4` is Audimat Mono Regular, 36 px, letter spacing 2.
//!
//! Precedence is read as: default entries in document order, then the
//! brand's entries in document order, each later value replacing an
//! earlier one. Only entries whose conditions are the preset's tag alone
//! apply; entries that also need other tags or a widget type are skipped.
//! Unverified against captures beyond the mining HUD's fonts.

use std::collections::HashMap;
use std::str::FromStr;

use sc_extract::generated::*;
use sc_extract::{DataPools, Guid, RecordStore};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::Canvas;
use crate::model::{Layout, Placement, Rect, WidgetId, WidgetKind};
use crate::text::{Provenance, Styled, TextExpr, TextPreset, TextSource, TextStyle};

impl TextPreset {
    /// The preset's position in `BB_TextFieldWidgetStylePreset`, which is
    /// the integer a text field passes to its canvas (`Title1` = 0 …
    /// `Body` = 11).
    pub fn ordinal(&self) -> Option<i64> {
        Some(match self {
            Self::Title1 => 0,
            Self::Title2 => 1,
            Self::Title3 => 2,
            Self::Title4 => 3,
            Self::Title5 => 4,
            Self::Heading1 => 5,
            Self::Heading2 => 6,
            Self::Heading3 => 7,
            Self::Heading4 => 8,
            Self::Heading5 => 9,
            Self::Heading6 => 10,
            Self::Body => 11,
            Self::Unrecognized(_) => return None,
        })
    }
}

/// What one style entry sets for a preset's tag.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PresetRule {
    /// The entry's name, e.g. `H4`.
    pub entry: String,
    /// The style tag the entry selects on.
    pub tag: Guid,
    /// Font style record (`FontStyleRecord`).
    pub font_style: Option<Guid>,
    /// Font size (`FontSize`).
    pub px: Option<f32>,
    /// Letter spacing (`LetterSpacing`).
    pub letter_spacing: Option<f32>,
    /// Line spacing (`LineSpacing`).
    pub line_spacing: Option<f32>,
    /// Kerning (`TextKerning`).
    pub kerning: Option<bool>,
}

/// The text field presets of the standard text field canvas.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextFields {
    canvas: Option<Guid>,
    /// The standard canvas itself, laid out per field by
    /// [`TextFields::label`].
    standard: Option<Canvas>,
    tags: HashMap<i64, Guid>,
    default: Vec<PresetRule>,
    brands: HashMap<Guid, Vec<PresetRule>>,
}

impl TextFields {
    /// `TextFieldWidgetStandard`, the canvas the client draws every text
    /// field without a canvas of its own through. No record references it
    /// (the client picks it), so it is pinned by its GUID; record GUIDs are
    /// stable across builds, and [`TextFields::build`] warns when it is
    /// gone.
    pub const STANDARD_CANVAS: &'static str = "ed45b6af-31ab-4726-893b-bea64fb91a49";

    /// Empty presets: nothing resolves.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read the presets of [`TextFields::STANDARD_CANVAS`].
    pub fn build(store: &RecordStore) -> Self {
        let guid = Guid::from_str(Self::STANDARD_CANVAS).expect("a valid GUID literal");
        let Some(canvas) =
            BuildingBlocks_Canvas::lookup(&store.records, &guid).and_then(|h| h.get(&store.pools))
        else {
            warn!(%guid, "standard text field canvas missing: text field presets stay unresolved");
            return Self::new();
        };
        let pools = &store.pools;
        if !crate::read::draws_parameter0(&canvas.operations, pools) {
            warn!(
                %guid,
                "standard text field canvas no longer draws ParamInput0: text field values read from it may be wrong"
            );
        }
        let tags = preset_tags(&canvas.operations, pools);
        if tags.is_empty() {
            warn!(%guid, "standard text field canvas has no preset switch");
        }
        let tag_set: Vec<Guid> = tags.values().copied().collect();
        let default = canvas
            .default_styles
            .and_then(|d| d.get(pools))
            .map(|d| rules(&d.entries, &tag_set, pools))
            .unwrap_or_default();
        let mut brands = HashMap::new();
        for b in canvas.brand_styles.iter().filter_map(|b| b.get(pools)) {
            // A block without a brand has no selector this crate can match.
            if let Some(brand) = b.brand_identifier {
                brands
                    .entry(brand)
                    .or_insert_with(Vec::new)
                    .extend(rules(&b.entries, &tag_set, pools));
            }
        }
        let standard = crate::project_one(guid, canvas, store);
        if text_widget(&standard).is_none() {
            warn!(%guid, "standard text field canvas has no bound text widget: no label boxes");
        }
        Self {
            canvas: Some(guid),
            standard: Some(standard),
            tags,
            default,
            brands,
        }
    }

    /// Where a text field's text is laid: the standard canvas's text widget
    /// (`TextInstance`) laid out at the field's size, placed in the field's
    /// canvas pixels. `field` is the text field's [`Layout`]; `None` when
    /// its rect is not [`Placement::Solved`] or the standard canvas is
    /// missing.
    ///
    /// LIVE 4.10: the text hangs from the field's top-left corner, spans
    /// its full width and is as tall as its lines ([`Placement::Anchored`]
    /// with no height), wrapping at that width. The field's alignment is
    /// passed in as parameters (`HorizontalTextAlignment`,
    /// `VerticalTextAlignment`), so right-aligned text ends at the field's
    /// right edge, and top-aligned text starts at its top; how a centred or
    /// bottom alignment moves text in a box as tall as its lines is not
    /// verified (the mining throttle's `Percentage` is centred). The field's
    /// `labelProperties` anchor and scale are not read by the standard
    /// canvas. Where the glyphs sit inside a line (ascent, side bearings)
    /// is font metrics, which this crate does not read.
    ///
    /// ```no_run
    /// # use sc_extract::{AssetConfig, AssetData, AssetSource, Datacore};
    /// # use sc_ui::{Canvases, TextFields, WidgetKind};
    /// # let install = sc_discovery::discover_primary()?;
    /// # let assets = AssetSource::from_install(&install)?;
    /// # let data = AssetData::extract(&assets, &AssetConfig::minimal())?;
    /// # let datacore = Datacore::parse(&assets, &data)?;
    /// let canvases = Canvases::build(datacore.records());
    /// let text_fields = TextFields::build(datacore.records());
    /// # let canvas = sc_ui::RecordCollection::values(&canvases).next().unwrap();
    /// for w in &canvas.widgets {
    ///     if matches!(w.kind, WidgetKind::TextField) {
    ///         println!("{}: {:?}", w.path, text_fields.label(&w.layout));
    ///     }
    /// }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn label(&self, field: &Layout) -> Option<Placement> {
        let canvas = self.standard.as_ref()?;
        let text = text_widget(canvas)?;
        let rect = field.placement.rect()?;
        let [sx, sy] = field.scale.map(|s| s.abs().max(f32::EPSILON));
        let layouts = canvas.layout([rect.w / sx, rect.h / sy]);
        let placed = &layouts.get(text.index())?.placement;
        let scale = |p: [f32; 2]| [rect.x + p[0] * sx, rect.y + p[1] * sy];
        Some(match placed {
            Placement::Solved(r) => {
                let [x, y] = scale([r.x, r.y]);
                Placement::Solved(Rect::new(x, y, r.w * sx, r.h * sy))
            }
            Placement::Anchored { point, pivot, size } => Placement::Anchored {
                point: scale(*point),
                pivot: *pivot,
                size: [size[0].map(|w| w * sx), size[1].map(|h| h * sy)],
            },
            Placement::Runtime => Placement::Runtime,
        })
    }

    /// The style tag a preset puts on its text.
    pub fn tag(&self, preset: &TextPreset) -> Option<Guid> {
        self.tags.get(&preset.ordinal()?).copied()
    }

    /// The brands with their own presets (`BuildingBlocks_Style` records).
    pub fn brands(&self) -> impl Iterator<Item = &Guid> + '_ {
        self.brands.keys()
    }

    /// The rules a preset gets, default ones first, then the brand's.
    pub fn rules(
        &self,
        preset: &TextPreset,
        brand: Option<&Guid>,
    ) -> Vec<(&PresetRule, Provenance)> {
        let Some(tag) = self.tag(preset) else {
            return Vec::new();
        };
        let mut out: Vec<(&PresetRule, Provenance)> = self
            .default
            .iter()
            .filter(|r| r.tag == tag)
            .map(|r| (r, Provenance::Preset))
            .collect();
        if let Some((brand, rules)) = brand.and_then(|b| self.brands.get_key_value(b)) {
            out.extend(rules.iter().filter(|r| r.tag == tag).map(|r| {
                (
                    r,
                    Provenance::Sheet {
                        record: *brand,
                        entry: r.entry.clone(),
                    },
                )
            }));
        }
        out
    }

    /// A text field's style with the unresolved values filled from its
    /// preset, as drawn under `brand` (`None`: no brand). Values the
    /// widget sets itself, and styles without a preset, are returned as
    /// they are.
    pub fn resolve(&self, style: &TextStyle, brand: Option<&Guid>) -> TextStyle {
        let mut out = style.clone();
        let Some(preset) = &style.preset else {
            return out;
        };
        fn fill<T: Clone>(slot: &mut Styled<T>, value: Option<T>, from: &Provenance) {
            if let Some(v) = value
                && !matches!(slot.from, Provenance::Inline)
            {
                *slot = Styled {
                    value: v,
                    from: from.clone(),
                };
            }
        }
        // Wrapping is the standard canvas's text widget's own.
        if let Some(t) = self
            .standard
            .as_ref()
            .and_then(|c| c.widget(text_widget(c)?))
            .and_then(|w| w.text.as_ref())
        {
            out.word_wrap = t.word_wrap;
        }
        for (rule, from) in self.rules(preset, brand) {
            fill(&mut out.font_style, rule.font_style.map(Some), &from);
            fill(&mut out.px, rule.px.map(Some), &from);
            fill(&mut out.letter_spacing, rule.letter_spacing, &from);
            fill(&mut out.line_spacing, rule.line_spacing, &from);
            fill(&mut out.kerning, rule.kerning, &from);
        }
        out
    }
}

/// The text widget a text field canvas draws its value with: the one whose
/// text is bound to a component parameter (`TextInstance` ← `Label`).
fn text_widget(canvas: &Canvas) -> Option<WidgetId> {
    canvas
        .widgets
        .iter()
        .find(|w| {
            matches!(w.kind, WidgetKind::Text)
                && matches!(
                    w.content,
                    Some(TextSource::Bound(TextExpr::Parameter { .. }))
                )
        })
        .map(|w| w.id)
}

/// Preset integer → tag, from the switch that sets the text's
/// `PrimaryStateTag`.
fn preset_tags(operations: &[BuildingBlocks_NodePtr], pools: &DataPools) -> HashMap<i64, Guid> {
    let mut out = HashMap::new();
    for op in operations {
        let BuildingBlocks_NodePtr::BuildingBlocks_BindingsStringField(h) = op else {
            continue;
        };
        let Some(field) = h.get(pools) else { continue };
        if !matches!(field.field, BB_StringField::PrimaryStateTag) {
            continue;
        }
        let Some(
            BuildingBlocks_BindingsStringBasePtr::BuildingBlocks_BindingsTagFromIntegerSwitch(s),
        ) = &field.input
        else {
            continue;
        };
        let Some(switch) = s.get(pools) else { continue };
        for pair in switch.values.iter().filter_map(|p| p.get(pools)) {
            if let Some(tag) = pair.second {
                out.insert(pair.first, tag);
            }
        }
    }
    out
}

/// The entries that select on exactly one of `tags`.
fn rules(
    entries: &[sc_extract::Handle<BuildingBlocks_StyleEntry>],
    tags: &[Guid],
    pools: &DataPools,
) -> Vec<PresetRule> {
    let mut out = Vec::new();
    for entry in entries.iter().filter_map(|e| e.get(pools)) {
        let Some(tag) = sole_tag(entry, pools).filter(|t| tags.contains(t)) else {
            continue;
        };
        let mut rule = PresetRule {
            entry: entry.name.clone(),
            tag,
            ..PresetRule::default()
        };
        for m in &entry.modifiers {
            match m {
                BuildingBlocks_FieldModifierBasePtr::BuildingBlocks_FieldModifierNumber(h) => {
                    let Some(n) = h.get(pools) else { continue };
                    match n.field {
                        BB_NumberField::FontSize => rule.px = Some(n.value),
                        BB_NumberField::LetterSpacing => rule.letter_spacing = Some(n.value),
                        BB_NumberField::LineSpacing => rule.line_spacing = Some(n.value),
                        _ => {}
                    }
                }
                BuildingBlocks_FieldModifierBasePtr::BuildingBlocks_FieldModifierBoolean(h) => {
                    if let Some(b) = h.get(pools)
                        && matches!(b.field, BB_BooleanField::TextKerning)
                    {
                        rule.kerning = Some(b.value);
                    }
                }
                BuildingBlocks_FieldModifierBasePtr::BuildingBlocks_FieldModifierRecordRef(h) => {
                    if let Some(Some(
                        BuildingBlocks_FieldModifierRecordRefTypeBasePtr::BuildingBlocks_FieldModifierRecordRefTypeFontStyleRecord(f),
                    )) = h.get(pools).map(|r| &r.field)
                        && let Some(font) = f.get(pools).and_then(|f| f.value)
                    {
                        rule.font_style = Some(font);
                    }
                }
                _ => {}
            }
        }
        out.push(rule);
    }
    out
}

/// The tag an entry selects on when one of its condition lists is a single
/// tag condition and nothing else.
fn sole_tag(entry: &BuildingBlocks_StyleEntry, pools: &DataPools) -> Option<Guid> {
    entry
        .conditions_list
        .iter()
        .filter_map(|l| l.get(pools))
        .find_map(|list| {
            match list.conditions.as_slice() {
            [BuildingBlocks_StyleSelectorConditionBasePtr::BuildingBlocks_StyleSelectorConditionTag(
                h,
            )] => h.get(pools).and_then(|c| c.tag),
            _ => None,
        }
        })
}
