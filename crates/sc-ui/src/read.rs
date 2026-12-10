//! Projection from the generated Building Blocks types into the curated
//! model: one dispatch over every widget type, the per-kind extras, and
//! the fold of a text binding graph into a [`TextExpr`].

use std::any::TypeId;
use std::collections::HashMap;

use sc_extract::generated::*;
use sc_extract::{DataPools, Guid, Handle, LocaleKey};

use crate::model::{
    CanvasSizing, Curve, CurveAxis, Dim, Edges, Flex, FlexAlign, FlexDirection, FlexWrap, Frame,
    SizeMode, WidgetKind,
};
use crate::text::{
    Choice, HAlign, NumberFormat, Operand, Styled, TextCase, TextExpr, TextPreset, TextSource,
    TextStyle, VAlign,
};

/// Identity of a pooled node: its type and pool slot. Different pointer
/// enums wrapping the same struct share the pool, so the key matches
/// across them (a widget's `parent` and the canvas's `scene` entry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct NodeKey(TypeId, u32);

impl NodeKey {
    fn of<T: 'static>(h: Handle<T>) -> Self {
        Self(TypeId::of::<T>(), h.slot())
    }
}

/// One widget as read, before ids, paths and placement are assigned.
pub(crate) struct RawWidget {
    pub key: NodeKey,
    pub parent: Option<NodeKey>,
    pub name: String,
    pub kind: RawKind,
    pub active: bool,
    pub affects_layout: bool,
    pub layer: u32,
    pub alpha: f32,
    pub frame: Frame,
    pub flex: Option<Flex>,
    pub curve: Option<Curve>,
    pub style_tags: Vec<Guid>,
    pub text: Option<TextStyle>,
    pub content: Option<TextSource>,
}

/// [`WidgetKind`] with the list template still a node key.
pub(crate) enum RawKind {
    Done(WidgetKind),
    List {
        template: Option<NodeKey>,
        array_variable: String,
    },
}

/// Every widget type `BuildingBlocks_WidgetBasePtr` holds in the records
/// `ui-buildingblocks` decodes. All share the flattened
/// `BuildingBlocks_WidgetBase` fields. Types the schema allows but no such
/// record uses (`ShapeWidget`, `WidgetLineList`, `EntityWidgetBase`,
/// `TogglerBase`, `TextureBase`, `WidgetCardTexture`, `WidgetRuntimeVolume`,
/// `WidgetSharedWindow`, `WidgetSharedWindowAtlasRegionBounds`) are not
/// generated under that feature and are skipped like unknown pointers.
macro_rules! with_widget_types {
    ($m:ident) => {
        $m! {
            BuildingBlocks_WidgetBase, BuildingBlocks_DisplayWidget, BuildingBlocks_WidgetList,
            BuildingBlocks_WidgetClone, BuildingBlocks_WidgetPolymorphic, BuildingBlocks_WidgetLine,
              BuildingBlocks_WidgetCircle,
            BuildingBlocks_WidgetPolygon, BuildingBlocks_WidgetCustomShape, BuildingBlocks_WidgetImage,
            BuildingBlocks_WidgetMovie, BuildingBlocks_WidgetText, BuildingBlocks_WidgetCanvas,
            BuildingBlocks_WidgetTickBox, BuildingBlocks_WidgetSlider, BuildingBlocks_WidgetEditBox,
            BuildingBlocks_WidgetParticleEffect, BuildingBlocks_WidgetDustVolume,
             BuildingBlocks_ActorEntityWidget,
            BuildingBlocks_GeneralEntityWidget, BuildingBlocks_GeometryEntityWidget,
            BuildingBlocks_VehicleEntityWidget, BuildingBlocks_WidgetLight,
            BuildingBlocks_WidgetEnvironmentProbe, BuildingBlocks_WidgetLighting,
            BuildingBlocks_WidgetCinematicLabel, BuildingBlocks_WidgetContainer,
            BuildingBlocks_WidgetWindow,
             BuildingBlocks_WidgetHoloVolume,

            BuildingBlocks_WidgetCard, BuildingBlocks_WidgetRuntimeImage, BuildingBlocks_WidgetSlice,
            BuildingBlocks_WidgetStrip,
            BuildingBlocks_WidgetBodyBackground, BuildingBlocks_WidgetForegroundOverlay,
            BuildingBlocks_WidgetIcon, BuildingBlocks_WidgetTextField, BuildingBlocks_WidgetTextEntry,
            BuildingBlocks_WidgetPagination, BuildingBlocks_WidgetRadioControl,
            BuildingBlocks_WidgetCheckboxControl, BuildingBlocks_WidgetToggleControl,
            BuildingBlocks_WidgetBadge, BuildingBlocks_WidgetLinearProgressMeter,
            BuildingBlocks_WidgetRadialProgressMeter, BuildingBlocks_WidgetSeparator,
            BuildingBlocks_WidgetLoadingIndicator, BuildingBlocks_WidgetManufacturerLogo,
            BuildingBlocks_ComponentLabelCaptionPair, BuildingBlocks_ComponentGeneralButton,
            BuildingBlocks_ComponentGeneralButtonSecondary, BuildingBlocks_ComponentGeneralButtonLarge,
            BuildingBlocks_ComponentRadioButton, BuildingBlocks_ComponentCheckboxButton,
            BuildingBlocks_ComponentToggleButton, BuildingBlocks_ComponentCustomButton,
            BuildingBlocks_ComponentCustomButtonSecondary, BuildingBlocks_ComponentGeneralListItem,
            BuildingBlocks_ComponentRadioListItem, BuildingBlocks_ComponentCheckboxListItem,
            BuildingBlocks_ComponentToggleListItem, BuildingBlocks_ComponentBadgeListItem,
            BuildingBlocks_ComponentCustomListItem, BuildingBlocks_TabListBase,
            BuildingBlocks_ComponentOptionTabList, BuildingBlocks_ComponentNavigationTabList,
            BuildingBlocks_ComponentLinearRangeSlider, BuildingBlocks_ComponentRadialRangeSlider,
            BuildingBlocks_ComponentMinMaxRangeSlider, BuildingBlocks_ComponentScrollBar,
            BuildingBlocks_ComponentNotification, BuildingBlocks_ComponentGeneralDropDownMenu,
            BuildingBlocks_ComponentCustomDropDownMenu,
        }
    };
}

macro_rules! define_widget_dispatch {
    ($($v:ident),* $(,)?) => {
        /// The node key of a widget pointer.
        pub(crate) fn widget_key(ptr: &BuildingBlocks_WidgetBasePtr) -> Option<NodeKey> {
            match ptr {
                $(BuildingBlocks_WidgetBasePtr::$v(h) => Some(NodeKey::of(*h)),)*
                _ => None,
            }
        }

        /// The base fields every widget type shares, plus its type name.
        fn read_base(ptr: &BuildingBlocks_WidgetBasePtr, pools: &DataPools) -> Option<RawWidget> {
            match ptr {
                $(BuildingBlocks_WidgetBasePtr::$v(h) => h.get(pools).map(|w| RawWidget {
                    key: NodeKey::of(*h),
                    parent: w.parent.as_ref().and_then(widget_key),
                    name: w.name.clone(),
                    kind: RawKind::Done(WidgetKind::Other {
                        type_name: stringify!($v).to_string(),
                    }),
                    active: w.is_active,
                    affects_layout: w.affects_layout,
                    layer: w.layer,
                    alpha: w.alpha,
                    frame: Frame {
                        position: vec2(w.position, pools, [0.0; 2]),
                        position_offset: vec2(w.position_offset, pools, [0.0; 2]),
                        z: z(w.position, pools) + z(w.position_offset, pools),
                        anchor: vec2(w.anchor, pools, [0.0; 2]),
                        pivot: vec2(w.pivot, pools, [0.0; 2]),
                        scale: vec2(w.scale, pools, [1.0; 2]),
                        width: dim(w.sizing, pools, |s| s.width),
                        height: dim(w.sizing, pools, |s| s.height),
                        padding: edges(w.padding, pools),
                        margin: edges(w.margin, pools),
                    },
                    flex: w.layout_policy.as_ref().and_then(|p| flex(p, pools)),
                    curve: w.radial_transform.and_then(|r| r.get(pools)).and_then(curve),
                    style_tags: w.style_tags.clone(),
                    text: None,
                    content: None,
                }),)*
                _ => None,
            }
        }
    };
}

with_widget_types!(define_widget_dispatch);

/// Read one widget: base fields, then what its kind adds.
pub(crate) fn read_widget(
    ptr: &BuildingBlocks_WidgetBasePtr,
    pools: &DataPools,
) -> Option<RawWidget> {
    let mut w = read_base(ptr, pools)?;
    match ptr {
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_DisplayWidget(_) => {
            w.kind = RawKind::Done(WidgetKind::Display);
        }
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetCircle(_) => {
            w.kind = RawKind::Done(WidgetKind::Circle);
        }
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetCard(_) => {
            w.kind = RawKind::Done(WidgetKind::Card);
        }
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetIcon(_) => {
            w.kind = RawKind::Done(WidgetKind::Icon);
        }
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetCustomShape(h) => {
            let svg = h
                .get(pools)
                .map(|s| s.svg_path.clone())
                .filter(|s| !s.is_empty());
            w.kind = RawKind::Done(WidgetKind::Shape { svg });
        }
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetCanvas(h) => {
            if let Some(c) = h.get(pools) {
                w.kind = RawKind::Done(WidgetKind::Canvas {
                    canvas: c.canvas,
                    sizing: canvas_sizing(&c.sizing_method),
                });
            }
        }
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetList(h) => {
            if let Some(l) = h.get(pools) {
                w.kind = RawKind::List {
                    template: l.target.as_ref().and_then(widget_key),
                    array_variable: l.array_variable.clone(),
                };
            }
        }
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetText(h) => {
            if let Some(t) = h.get(pools) {
                w.kind = RawKind::Done(WidgetKind::Text);
                w.text = Some(TextStyle {
                    font_style: Styled::inline(t.font_style),
                    px: Styled::inline(Some(t.font_size)),
                    case: Styled::inline(text_case(&t.case_modifier)),
                    h_align: Styled::inline(h_align(&t.text_alignment)),
                    v_align: Styled::inline(v_align(&t.vertical_alignment)),
                    letter_spacing: Styled::inline(t.letter_spacing),
                    line_spacing: Styled::inline(t.line_spacing),
                    kerning: Styled::inline(t.kerning),
                    preset: None,
                    word_wrap: t.word_wrap,
                    auto_size: [t.horizontal_auto_size, t.vertical_auto_size],
                });
                w.content = non_empty(&t.loc_string).map(TextSource::Static);
            }
        }
        BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetTextField(h) => {
            if let Some(t) = h.get(pools) {
                w.kind = RawKind::Done(WidgetKind::TextField);
                let label = t.label_properties.and_then(|l| l.get(pools));
                w.text = Some(TextStyle {
                    // A text field draws through its component canvas; font
                    // and size come from the preset and style sheets.
                    font_style: Styled::unresolved(None),
                    px: Styled::unresolved(None),
                    case: Styled::inline(
                        label.map_or(TextCase::None, |l| text_case(&l.case_modifier)),
                    ),
                    h_align: Styled::inline(h_align(&t.text_alignment)),
                    v_align: Styled::inline(v_align(&t.vertical_text_alignment)),
                    letter_spacing: Styled::unresolved(0.0),
                    line_spacing: Styled::unresolved(0.0),
                    kerning: Styled::unresolved(false),
                    preset: label.map(|l| text_preset(&l.style)),
                    word_wrap: false,
                    auto_size: [false, false],
                });
                w.content = label
                    .filter(|l| l.show)
                    .and_then(|l| non_empty(&l.label))
                    .map(TextSource::Static);
            }
        }
        _ => {}
    }
    Some(w)
}

/// Whether a component canvas draws its `ParamInput0` parameter as text:
/// some `Text` binding of it reads that parameter. True for the standard
/// text field canvas (`TextInstance` ← `Label`), which is what lets
/// [`text_bindings`] read a text field's `ParamInput0` binding as its text.
pub(crate) fn draws_parameter0(operations: &[BuildingBlocks_NodePtr], pools: &DataPools) -> bool {
    operations.iter().any(|op| {
        let BuildingBlocks_NodePtr::BuildingBlocks_BindingsLocalizedField(h) = op else {
            return false;
        };
        h.get(pools).is_some_and(|f| {
            matches!(f.field, BB_LocalizedField::Text)
                && matches!(
                    &f.input,
                    Some(BuildingBlocks_BindingsLocalizedBasePtr::BuildingBlocks_BindingsLocalizedComponentParameter(p))
                        if p.get(pools).is_some_and(|p| matches!(p.parameter, BB_ComponentParameter::ParamInput0))
                )
        })
    })
}

/// Text bindings of a canvas: widget → the folded expression bound to what
/// it draws. For a text widget that is its `Text` field; for a text field
/// drawn by the standard canvas it is `ParamInput0`, the component
/// parameter that canvas draws as its text ([`draws_parameter0`]).
pub(crate) fn text_bindings(
    operations: &[BuildingBlocks_NodePtr],
    pools: &DataPools,
) -> HashMap<NodeKey, TextExpr> {
    let mut out = HashMap::new();
    for op in operations {
        let BuildingBlocks_NodePtr::BuildingBlocks_BindingsLocalizedField(h) = op else {
            continue;
        };
        let Some(field) = h.get(pools) else { continue };
        let draws_text = match (&field.field, &field.widget) {
            (BB_LocalizedField::Text, _) => true,
            (
                BB_LocalizedField::ParamInput0,
                Some(BuildingBlocks_WidgetBasePtr::BuildingBlocks_WidgetTextField(t)),
            ) => {
                // A text field with a canvas of its own draws whichever
                // parameter that canvas binds; only the standard one's is
                // known.
                t.get(pools).is_some_and(|t| t.canvas.is_none())
            }
            _ => false,
        };
        if !draws_text {
            continue;
        }
        let Some(widget) = field.widget.as_ref().and_then(widget_key) else {
            continue;
        };
        let expr = match &field.input {
            Some(input) => fold_localized(input, pools, 0),
            None => TextExpr::Missing,
        };
        out.insert(widget, expr);
    }
    out
}

/// Deepest chain the fold follows before giving up (guards cycles).
const MAX_DEPTH: u32 = 32;

fn fold_localized(
    ptr: &BuildingBlocks_BindingsLocalizedBasePtr,
    pools: &DataPools,
    depth: u32,
) -> TextExpr {
    use BuildingBlocks_BindingsLocalizedBasePtr as L;
    if depth > MAX_DEPTH {
        return opaque(ptr);
    }
    let next = |p: &Option<L>| match p {
        Some(p) => fold_localized(p, pools, depth + 1),
        None => TextExpr::Missing,
    };
    let folded = match ptr {
        L::BuildingBlocks_BindingsLocalizedVariable(h) => {
            h.get(pools).map(|n| TextExpr::Variable {
                binding: n.binding.clone(),
            })
        }
        L::BuildingBlocks_BindingsLocalizedComponentParameter(h) => {
            h.get(pools).map(|n| TextExpr::Parameter {
                name: n.name.clone(),
                default: n.default_value.clone(),
            })
        }
        L::BuildingBlocks_BindingsLocalizedFromNumber(h) => {
            h.get(pools).map(|n| TextExpr::Number {
                format: NumberFormat::Decimal {
                    places: n.n_places,
                    zeros: n.n_zeros,
                    trailing_zeros: n.trailing_zeros,
                    separators: n.with_separators,
                },
                input: number_operand(n.input.as_ref(), pools, depth + 1),
            })
        }
        L::BuildingBlocks_BindingsLocalizedFromInteger(h) => {
            h.get(pools).map(|n| TextExpr::Number {
                format: NumberFormat::Integer {
                    zeros: n.default_nzeros,
                    separators: n.with_separators,
                },
                input: integer_operand(n.input.as_ref(), pools, depth + 1),
            })
        }
        L::BuildingBlocks_BindingsLocalizedSIUnitFromNumber(h) => {
            h.get(pools).map(|n| TextExpr::Number {
                format: NumberFormat::SiUnit {
                    places: n.n_places,
                    separators: n.with_separators,
                    unit: n.unit_suffix.as_dcb_str().to_string(),
                    forced_prefix: n.forced_siprefix.as_dcb_str().to_string(),
                },
                input: number_operand(n.input.as_ref(), pools, depth + 1),
            })
        }
        L::BuildingBlocks_BindingsLocalizedCurrencyFromNumber(h) => {
            h.get(pools).map(|n| TextExpr::Number {
                format: NumberFormat::Currency {
                    significant_figures: n.num_significant_figures,
                    places: n.num_decimal_places,
                    separators: n.with_separators,
                },
                input: number_operand(n.input.as_ref(), pools, depth + 1),
            })
        }
        L::BuildingBlocks_BindingsLocalizationFromDistance(h) => {
            h.get(pools).map(|n| TextExpr::Number {
                format: NumberFormat::Distance {
                    places: n.num_decimal_places,
                    with_space: n.with_space,
                },
                input: number_operand(n.input.as_ref(), pools, depth + 1),
            })
        }
        L::BuildingBlocks_BindingsLocalizationTimeFormat(h) => {
            h.get(pools).map(|n| TextExpr::Number {
                format: NumberFormat::Time {
                    clock: n.use_clock_formatting,
                },
                input: number_operand(n.input.as_ref(), pools, depth + 1),
            })
        }
        L::BindingsOperations_LocalizationCombine(h) => h.get(pools).map(|n| {
            let value = || match non_empty(&n.value) {
                Some(k) => TextExpr::Literal(k),
                None => TextExpr::Missing,
            };
            let parts = match (&n.input_l, &n.input_r) {
                (Some(_), Some(_)) => vec![next(&n.input_l), next(&n.input_r)],
                (Some(_), None) => vec![next(&n.input_l), value()],
                (None, Some(_)) => vec![value(), next(&n.input_r)],
                (None, None) => vec![value()],
            };
            TextExpr::Combine {
                parts,
                with_space: n.with_space,
            }
        }),
        L::BuildingBlocks_BindingsLocalizedFromBoolean(h) => h.get(pools).map(|n| {
            let side = |input: &Option<L>, key: &LocaleKey| match input {
                Some(_) => next(input),
                None => literal(key),
            };
            TextExpr::Choice {
                options: vec![
                    Choice {
                        when: Some(1),
                        text: side(&n.input_true, &n.is_true),
                    },
                    Choice {
                        when: Some(0),
                        text: side(&n.input_false, &n.is_false),
                    },
                ],
            }
        }),
        L::BuildingBlocks_BindingsLocalizationFromIntegerSwitch(h) => h.get(pools).map(|n| {
            let mut options: Vec<Choice> = n
                .values
                .iter()
                .filter_map(|pair| pair.get(pools))
                .map(|pair| Choice {
                    when: Some(pair.first),
                    text: match &pair.second_override {
                        Some(_) => next(&pair.second_override),
                        None => literal(&pair.second),
                    },
                })
                .collect();
            options.push(Choice {
                when: None,
                text: match &n.default_override {
                    Some(_) => next(&n.default_override),
                    None => literal(&n.default_value),
                },
            });
            TextExpr::Choice { options }
        }),
        L::BuildingBlocks_BindingsLocalizedModifyCase(h) => h.get(pools).map(|n| TextExpr::Case {
            case: text_case(&n.case_modifier),
            input: Box::new(next(&n.input)),
        }),
        _ => None,
    };
    folded.unwrap_or_else(|| opaque(ptr))
}

/// Follow a number through pass-through steps to the variable it reads.
fn number_operand(
    ptr: Option<&BuildingBlocks_BindingsNumberBasePtr>,
    pools: &DataPools,
    depth: u32,
) -> Operand {
    use BuildingBlocks_BindingsNumberBasePtr as N;
    let mut cur = ptr;
    for _ in depth..MAX_DEPTH {
        cur = match cur {
            Some(N::BuildingBlocks_BindingsNumberVariable(h)) => {
                return Operand {
                    variable: h.get(pools).map(|v| v.binding.clone()),
                };
            }
            Some(N::BuildingBlocks_BindingsNumberArithmatic(h)) => match h.get(pools) {
                // A constant operand keeps it a pass-through; a second
                // input makes it a computed value.
                Some(a) if a.input_b.is_none() => a.input.as_ref(),
                _ => break,
            },
            Some(N::BuildingBlocks_BindingsNumberClamp(h)) => {
                h.get(pools).and_then(|c| c.input.as_ref())
            }
            Some(N::BuildingBlocks_BindingsNumberRound(h)) => {
                h.get(pools).and_then(|r| r.input.as_ref())
            }
            Some(N::BuildingBlocks_BindingsNumberFromInteger(h)) => {
                return h
                    .get(pools)
                    .map(|n| integer_operand(n.input.as_ref(), pools, depth + 1))
                    .unwrap_or(Operand { variable: None });
            }
            _ => break,
        };
    }
    Operand { variable: None }
}

/// Follow an integer to the variable it reads.
fn integer_operand(
    ptr: Option<&BuildingBlocks_BindingsIntegerBasePtr>,
    pools: &DataPools,
    _depth: u32,
) -> Operand {
    match ptr {
        Some(BuildingBlocks_BindingsIntegerBasePtr::BuildingBlocks_BindingsIntegerVariable(h)) => {
            Operand {
                variable: h.get(pools).map(|v| v.binding.clone()),
            }
        }
        _ => Operand { variable: None },
    }
}

fn literal(key: &LocaleKey) -> TextExpr {
    match non_empty(key) {
        Some(k) => TextExpr::Literal(k),
        None => TextExpr::Missing,
    }
}

/// A binding node this crate does not fold, labelled by its DCB type
/// (read from the pointer's `Debug` form, `Type(Handle<…>(n))`; a label
/// only, never matched on).
fn opaque(ptr: &impl std::fmt::Debug) -> TextExpr {
    let debug = format!("{ptr:?}");
    let type_name = debug.split('(').next().unwrap_or_default().to_string();
    TextExpr::Opaque { type_name }
}

fn non_empty(key: &LocaleKey) -> Option<LocaleKey> {
    (!key.as_str().is_empty()).then(|| key.clone())
}

fn vec2(h: Option<Handle<Vec3>>, pools: &DataPools, default: [f32; 2]) -> [f32; 2] {
    h.and_then(|h| h.get(pools)).map_or(default, |v| [v.x, v.y])
}

fn z(h: Option<Handle<Vec3>>, pools: &DataPools) -> f32 {
    h.and_then(|h| h.get(pools)).map_or(0.0, |v| v.z)
}

fn dim(
    sizing: Option<Handle<BuildingBlocks_Size>>,
    pools: &DataPools,
    axis: impl Fn(&BuildingBlocks_Size) -> Option<Handle<BuildingBlocks_FixedOrRelativeValue>>,
) -> Dim {
    sizing
        .and_then(|s| s.get(pools))
        .and_then(axis)
        .and_then(|v| v.get(pools))
        .map_or_else(Dim::default, |v| Dim {
            value: v.value,
            mode: size_mode(&v.behavior),
        })
}

fn edges(h: Option<Handle<BuildingBlocks_TRBL>>, pools: &DataPools) -> Edges {
    h.and_then(|h| h.get(pools))
        .map_or_else(Edges::default, |e| Edges {
            top: e.top,
            right: e.right,
            bottom: e.bottom,
            left: e.left,
        })
}

fn flex(p: &BuildingBlocks_LayoutPolicyBasePtr, pools: &DataPools) -> Option<Flex> {
    let BuildingBlocks_LayoutPolicyBasePtr::BuildingBlocks_FlexContainer(h) = p else {
        return None;
    };
    h.get(pools).map(|f| Flex {
        direction: match &f.direction {
            BB_FlexDirection::Row => FlexDirection::Row,
            BB_FlexDirection::RowReverse => FlexDirection::RowReverse,
            BB_FlexDirection::Column => FlexDirection::Column,
            BB_FlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
            BB_FlexDirection::Unrecognized(s) => FlexDirection::Unrecognized(s.clone()),
        },
        wrap: match &f.wrap {
            BB_FlexWrap::Wrap => FlexWrap::Wrap,
            BB_FlexWrap::WrapReverse => FlexWrap::WrapReverse,
            BB_FlexWrap::NoWrap => FlexWrap::NoWrap,
            BB_FlexWrap::NoWrapInfinite => FlexWrap::NoWrapInfinite,
            BB_FlexWrap::Unrecognized(s) => FlexWrap::Unrecognized(s.clone()),
        },
        justify: axis_justification(&f.axis_justification),
        cross_justify: axis_justification(&f.cross_axis_justification),
        align_items: match &f.item_alignment {
            BB_FlexItemAlignment::Start => FlexAlign::Start,
            BB_FlexItemAlignment::End => FlexAlign::End,
            BB_FlexItemAlignment::Center => FlexAlign::Center,
            BB_FlexItemAlignment::Stretch => FlexAlign::Stretch,
            BB_FlexItemAlignment::Unrecognized(s) => FlexAlign::Unrecognized(s.clone()),
        },
        column_spacing: f.column_spacing,
        row_spacing: f.row_spacing,
    })
}

fn curve(r: &BuildingBlocks_RadialTransform) -> Option<Curve> {
    (r.transform_multiplier != 0.0).then(|| Curve {
        fraction: r.transform_multiplier,
        axis: match &r.curvature_axis {
            BB_CurvatureAxis::X => CurveAxis::X,
            BB_CurvatureAxis::Y => CurveAxis::Y,
            BB_CurvatureAxis::Z => CurveAxis::Z,
            other => CurveAxis::Unrecognized(other.as_dcb_str().to_string()),
        },
        conic_slant: r.conic_slant_factor,
    })
}

fn axis_justification(j: &BB_FlexAxisJustification) -> FlexAlign {
    match j {
        BB_FlexAxisJustification::Start => FlexAlign::Start,
        BB_FlexAxisJustification::End => FlexAlign::End,
        BB_FlexAxisJustification::Center => FlexAlign::Center,
        BB_FlexAxisJustification::SpaceBetween => FlexAlign::SpaceBetween,
        BB_FlexAxisJustification::SpaceAround => FlexAlign::SpaceAround,
        BB_FlexAxisJustification::SpaceEvenly => FlexAlign::SpaceEvenly,
        BB_FlexAxisJustification::Stretch => FlexAlign::Stretch,
        BB_FlexAxisJustification::Unrecognized(s) => FlexAlign::Unrecognized(s.clone()),
    }
}

fn size_mode(b: &BB_SizeBehavior) -> SizeMode {
    match b {
        BB_SizeBehavior::Fixed => SizeMode::Fixed,
        BB_SizeBehavior::Percent => SizeMode::Percent,
        BB_SizeBehavior::PercentOfX => SizeMode::PercentOfWidth,
        BB_SizeBehavior::PercentOfY => SizeMode::PercentOfHeight,
        BB_SizeBehavior::PercentOfZ => SizeMode::PercentOfDepth,
        BB_SizeBehavior::Auto => SizeMode::Auto,
        BB_SizeBehavior::Unrecognized(s) => SizeMode::Unrecognized(s.clone()),
    }
}

fn canvas_sizing(m: &BB_CanvasWidgetSizingMethod) -> CanvasSizing {
    match m {
        BB_CanvasWidgetSizingMethod::Size => CanvasSizing::Size,
        BB_CanvasWidgetSizingMethod::Scale => CanvasSizing::Scale,
        BB_CanvasWidgetSizingMethod::Unrecognized(s) => CanvasSizing::Unrecognized(s.clone()),
    }
}

fn text_case(c: &BB_BindingsCaseModifierType) -> TextCase {
    match c {
        BB_BindingsCaseModifierType::None => TextCase::None,
        BB_BindingsCaseModifierType::Upper => TextCase::Upper,
        BB_BindingsCaseModifierType::Lower => TextCase::Lower,
        BB_BindingsCaseModifierType::Pascal => TextCase::Pascal,
        BB_BindingsCaseModifierType::Camel => TextCase::Camel,
        BB_BindingsCaseModifierType::Unrecognized(s) => TextCase::Unrecognized(s.clone()),
    }
}

fn h_align(a: &BB_TextAlignment) -> HAlign {
    match a {
        BB_TextAlignment::Left => HAlign::Left,
        BB_TextAlignment::Center => HAlign::Center,
        BB_TextAlignment::Right => HAlign::Right,
        BB_TextAlignment::Justify => HAlign::Justify,
        BB_TextAlignment::Unrecognized(s) => HAlign::Unrecognized(s.clone()),
    }
}

fn v_align(a: &BB_VerticalTextAlignment) -> VAlign {
    match a {
        BB_VerticalTextAlignment::Top => VAlign::Top,
        BB_VerticalTextAlignment::Center => VAlign::Center,
        BB_VerticalTextAlignment::Bottom => VAlign::Bottom,
        BB_VerticalTextAlignment::Unrecognized(s) => VAlign::Unrecognized(s.clone()),
    }
}

fn text_preset(p: &BB_TextFieldWidgetStylePreset) -> TextPreset {
    use BB_TextFieldWidgetStylePreset as P;
    match p {
        P::Title1 => TextPreset::Title1,
        P::Title2 => TextPreset::Title2,
        P::Title3 => TextPreset::Title3,
        P::Title4 => TextPreset::Title4,
        P::Title5 => TextPreset::Title5,
        P::Heading1 => TextPreset::Heading1,
        P::Heading2 => TextPreset::Heading2,
        P::Heading3 => TextPreset::Heading3,
        P::Heading4 => TextPreset::Heading4,
        P::Heading5 => TextPreset::Heading5,
        P::Heading6 => TextPreset::Heading6,
        P::Body => TextPreset::Body,
        P::Unrecognized(s) => TextPreset::Unrecognized(s.clone()),
    }
}
