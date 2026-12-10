//! The curated widget model: identity, kind, raw geometry inputs and the
//! solved placement.

use sc_extract::Guid;
use serde::{Deserialize, Serialize};

use crate::expr::ColorSource;
use crate::text::{TextSource, TextStyle};

/// A widget's index in its canvas's arena ([`crate::Canvas::widgets`]).
///
/// Stable within one game build only. Across builds, key on
/// [`Widget::path`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WidgetId(pub u32);

impl WidgetId {
    /// The arena index as a `usize`.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// An axis-aligned rectangle in a canvas's reference pixels (y grows down).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// A rectangle from its left, top, width and height.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// The same rectangle moved by `(dx, dy)`.
    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }
}

/// How one axis of a widget's size is given (`BB_SizeBehavior`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SizeMode {
    /// Reference pixels.
    Fixed,
    /// A fraction of the parent's size on the same axis.
    Percent,
    /// A fraction of the widget's own width, when sizing its height (an
    /// aspect lock); of the parent's width when sizing its width.
    PercentOfWidth,
    /// A fraction of the widget's own height, when sizing its width; of the
    /// parent's height when sizing its height.
    PercentOfHeight,
    /// A fraction of the parent's depth (3D canvases).
    PercentOfDepth,
    /// Sized by the content at runtime (text, list items). The value is
    /// the design-time size and is not used by the solve.
    Auto,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// One axis of a widget's size: a value and how to read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dim {
    /// The raw value (pixels for [`SizeMode::Fixed`], a fraction for the
    /// percent modes).
    pub value: f32,
    /// How [`Dim::value`] is read.
    pub mode: SizeMode,
}

impl Default for Dim {
    fn default() -> Self {
        Self {
            value: 0.0,
            mode: SizeMode::Fixed,
        }
    }
}

/// Top, right, bottom and left insets in reference pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Edges {
    /// Top inset.
    pub top: f32,
    /// Right inset.
    pub right: f32,
    /// Bottom inset.
    pub bottom: f32,
    /// Left inset.
    pub left: f32,
}

/// The raw geometry a widget declares, before any solve. Kept so a
/// consumer can check the solve against captures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// `position`: offset of the pivot point from the anchor point.
    pub position: [f32; 2],
    /// `positionOffset`, added to [`Frame::position`].
    pub position_offset: [f32; 2],
    /// The third component of `position` plus `positionOffset`'s: where
    /// the widget sits along a 3D scene's depth axis (a ship HUD root
    /// scene: metres away from the viewer). Not used by the 2D solve;
    /// [`crate::Surface::card`] takes a card's.
    pub z: f32,
    /// `anchor`: the point in the parent (fractions of its size) the
    /// widget hangs from.
    pub anchor: [f32; 2],
    /// `pivot`: the point in the widget (fractions of its size) placed at
    /// the anchor.
    pub pivot: [f32; 2],
    /// `scale`, applied about the pivot point to the widget and everything
    /// inside it ([`Layout::scale`]).
    pub scale: [f32; 2],
    /// Width.
    pub width: Dim,
    /// Height.
    pub height: Dim,
    /// Inner insets of the widget.
    pub padding: Edges,
    /// Outer insets, used between flex items.
    pub margin: Edges,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            position: [0.0; 2],
            position_offset: [0.0; 2],
            z: 0.0,
            anchor: [0.0; 2],
            pivot: [0.0; 2],
            scale: [1.0; 2],
            width: Dim::default(),
            height: Dim::default(),
            padding: Edges::default(),
            margin: Edges::default(),
        }
    }
}

/// Main axis of a flex container (`BB_FlexDirection`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FlexDirection {
    /// Left to right.
    Row,
    /// Right to left.
    RowReverse,
    /// Top to bottom.
    Column,
    /// Bottom to top.
    ColumnReverse,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// Flex line wrapping (`BB_FlexWrap`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FlexWrap {
    /// Start a new line when the main axis is full.
    Wrap,
    /// Wrap, new lines towards the start.
    WrapReverse,
    /// One line.
    NoWrap,
    /// One line that never shrinks its items.
    NoWrapInfinite,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// Placement of items or lines along an axis (`BB_FlexAxisJustification`,
/// `BB_FlexItemAlignment`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FlexAlign {
    /// At the start.
    Start,
    /// At the end.
    End,
    /// Centred.
    Center,
    /// Free space between items.
    SpaceBetween,
    /// Free space around items.
    SpaceAround,
    /// Free space evenly before, between and after items.
    SpaceEvenly,
    /// Items stretched to fill.
    Stretch,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// A flex container's layout policy (`BuildingBlocks_FlexContainer`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flex {
    /// Main axis.
    pub direction: FlexDirection,
    /// Line wrapping.
    pub wrap: FlexWrap,
    /// Placement of items along the main axis.
    pub justify: FlexAlign,
    /// Placement of lines along the cross axis.
    pub cross_justify: FlexAlign,
    /// Placement of each item on the cross axis.
    pub align_items: FlexAlign,
    /// Gap between items placed side by side (horizontally).
    pub column_spacing: f32,
    /// Gap between items placed one under another (vertically).
    pub row_spacing: f32,
}

/// The axis a widget bends about (`BB_CurvatureAxis`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CurveAxis {
    /// The canvas's x axis.
    X,
    /// The canvas's y axis.
    Y,
    /// The canvas's z axis, the normal of its plane: the widget bends
    /// within the canvas plane (the mining HUD's arcs).
    Z,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// A widget drawn bent along a circle (`radialTransform`). The layout
/// stays flat: [`Widget::layout`] is the unbent rect.
///
/// [`Curve::fraction`] reads as the part of a full circle the widget's
/// length bends through, so its chord is `sin(πf) / (πf)` of that length.
/// Checked on one widget only: the mining charge arc
/// (`HUD_Base_MiningPowerComponent/Curvature`, `f` = 0.26) predicts a
/// chord of 0.892 of its flat height, and sc-screenscan traced 0.88 on
/// Golem screenshots. Which way it bends and how children follow
/// (`radialTransformChild`) are not read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    /// `transformMultiplier`: the fraction of a full circle the widget's
    /// length bends through. Never 0 (a widget with 0 has no curve).
    pub fraction: f32,
    /// `curvatureAxis`: the axis it bends about.
    pub axis: CurveAxis,
    /// `conicSlantFactor`: raw, 0 on every mining arc; meaning unverified.
    pub conic_slant: f32,
}

/// How a canvas widget lays out the canvas it hosts
/// (`BB_CanvasWidgetSizingMethod`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CanvasSizing {
    /// The hosted canvas is laid out at the widget's size.
    Size,
    /// The hosted canvas keeps its own size and is scaled into the widget.
    Scale,
    /// A value this crate does not know, as the DCB spells it.
    Unrecognized(String),
}

/// What a widget is. Widget types this crate does not single out keep
/// their DCB type name in [`WidgetKind::Other`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WidgetKind {
    /// A plain container or panel (`BuildingBlocks_DisplayWidget`).
    Display,
    /// Text drawn by the widget itself (`BuildingBlocks_WidgetText`).
    Text,
    /// A text component (`BuildingBlocks_WidgetTextField`): its text is
    /// drawn by a component canvas, styled by a preset. Its
    /// [`Widget::content`] is the value bound to it (the binding on its
    /// `ParamInput0`, which the standard canvas draws as its text) or, with
    /// none, its static label.
    TextField,
    /// A list repeating a template once per element of a runtime array
    /// (`BuildingBlocks_WidgetList`).
    List {
        /// The template widget (a root of [`crate::Canvas::library`]).
        template: Option<WidgetId>,
        /// The runtime array the list repeats over, e.g. `depositComposition`.
        array_variable: String,
    },
    /// A widget hosting another canvas (`BuildingBlocks_WidgetCanvas`).
    Canvas {
        /// The hosted canvas.
        canvas: Option<Guid>,
        /// How the hosted canvas is sized.
        sizing: CanvasSizing,
    },
    /// A vector shape (`BuildingBlocks_WidgetCustomShape`).
    Shape {
        /// The SVG drawn, an in-archive path under `Data/`. `None` when
        /// set only at runtime.
        svg: Option<String>,
    },
    /// A circle (`BuildingBlocks_WidgetCircle`).
    Circle,
    /// An icon component (`BuildingBlocks_WidgetIcon`).
    Icon,
    /// A card container (`BuildingBlocks_WidgetCard`).
    Card,
    /// Any other widget type.
    Other {
        /// The DCB struct name, e.g. `BuildingBlocks_WidgetImage`.
        type_name: String,
    },
}

/// Where a widget sits in its canvas, as far as the data decides it.
///
/// Rects and points are canvas-local reference pixels at the size the
/// canvas was laid out at ([`crate::Canvas::size`] for [`Widget::layout`]).
/// For a part of a list template this is the first instance; [`Repeat`]
/// gives the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Placement {
    /// Fully decided by the data.
    Solved(Rect),
    /// The widget hangs from a fixed point but its size depends on runtime
    /// content (an auto-sized text or list). The pivot point of the widget
    /// sits on `point`; a known size on one axis is kept.
    Anchored {
        /// The point the widget's pivot sits on.
        point: [f32; 2],
        /// Which point of the widget sits on [`Placement::Anchored::point`]
        /// (fractions of its size: `[0, 0.5]` is the left edge's middle,
        /// so text grows rightwards from there).
        pivot: [f32; 2],
        /// The size on each axis, where the data fixes it.
        size: [Option<f32>; 2],
    },
    /// Depends on runtime state, or on a layout this crate does not solve.
    Runtime,
}

impl Placement {
    /// The rect when the data fully decides it.
    pub fn rect(&self) -> Option<Rect> {
        match self {
            Self::Solved(r) => Some(*r),
            _ => None,
        }
    }

    /// The same placement moved by `(dx, dy)`.
    pub fn offset(&self, dx: f32, dy: f32) -> Self {
        match self {
            Self::Solved(r) => Self::Solved(r.offset(dx, dy)),
            Self::Anchored { point, pivot, size } => Self::Anchored {
                point: [point[0] + dx, point[1] + dy],
                pivot: *pivot,
                size: *size,
            },
            Self::Runtime => Self::Runtime,
        }
    }
}

/// How a list repeats its template: the placement is the first instance;
/// instance `n` (0-based) sits on line `n / per_line` at position
/// `n % per_line` (all on one line without `per_line`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Repeat {
    /// The list that repeats the template.
    pub list: WidgetId,
    /// Offset from one instance to the next on a line.
    pub step: [f32; 2],
    /// Instances per line before wrapping, when the list wraps.
    pub per_line: Option<u32>,
    /// Offset from one line to the next.
    pub line_step: [f32; 2],
}

impl Repeat {
    /// The offset of instance `n` from the first.
    pub fn offset(&self, n: u32) -> [f32; 2] {
        let (line, col) = match self.per_line {
            Some(k) if k > 0 => (n / k, n % k),
            _ => (0, n),
        };
        let (line, col) = (line as f32, col as f32);
        [
            col * self.step[0] + line * self.line_step[0],
            col * self.step[1] + line * self.line_step[1],
        ]
    }
}

/// A widget's solved layout: where it sits, and how it repeats when it is
/// part of a list template. In the canvas's pixels with every `scale` on
/// the way applied, the widget's own included.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// Where it sits (the first instance, for a list template's part).
    pub placement: Placement,
    /// How a list repeats it.
    pub repeat: Option<Repeat>,
    /// Canvas pixels per pixel of the widget's own content: the product of
    /// its own and its ancestors' `scale` (negative where one flips).
    pub scale: [f32; 2],
}

impl Layout {
    /// Where instance `n` sits: the placement itself without a repeat.
    pub fn instance(&self, n: u32) -> Placement {
        match &self.repeat {
            Some(r) => {
                let [dx, dy] = r.offset(n);
                self.placement.offset(dx, dy)
            }
            None => self.placement.clone(),
        }
    }
}

/// One widget of a canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    /// Index in [`crate::Canvas::widgets`].
    pub id: WidgetId,
    /// Slash-joined names from the root, e.g. `Base/Mass_Holder/Mass_Result`.
    /// A name repeated among siblings gets its index (`LineWork[1]`); an
    /// unnamed widget is `_`. The key to use across game builds.
    pub path: String,
    /// The widget's own name (may be empty).
    pub name: String,
    /// The parent, `None` for a root.
    pub parent: Option<WidgetId>,
    /// Children in document order.
    pub children: Vec<WidgetId>,
    /// What the widget is.
    pub kind: WidgetKind,
    /// Whether the widget starts active (`isActive`).
    pub active: bool,
    /// Whether it takes part in its parent's layout (`affectsLayout`).
    pub affects_layout: bool,
    /// Draw layer.
    pub layer: u32,
    /// Opacity.
    pub alpha: f32,
    /// The raw geometry inputs.
    pub frame: Frame,
    /// The flex policy when the widget lays its children out as a flex
    /// container.
    pub flex: Option<Flex>,
    /// How the widget is drawn bent, when it is.
    pub curve: Option<Curve>,
    /// The colour a binding draws it in (`FillColor`; for text, the text's
    /// colour), when one does. The widget's own static colour is not read.
    pub fill: Option<ColorSource>,
    /// Style tags (tag-database GUIDs) that style sheets select on.
    pub style_tags: Vec<Guid>,
    /// How its text is drawn, for text widgets.
    pub text: Option<TextStyle>,
    /// What its text says, for text widgets.
    pub content: Option<TextSource>,
    /// Where it sits at the canvas's own size.
    pub layout: Layout,
}
