//! Star Citizen's Building Blocks UI as data: HUD and screen canvases with
//! their widget trees, text styles, text sources and the layout the data
//! decides on its own.
//!
//! Every Building Blocks screen is a `BuildingBlocks_Canvas` record: a
//! widget arena (panels, texts, lists, shapes, nested canvases) with a
//! binding graph that fills it at runtime. This crate reads the static
//! part, so a screen reader knows where to look and how the text is drawn
//! without learning it from captures:
//!
//! - [`Canvases`]: every canvas, each a [`Canvas`] of [`Widget`]s with a
//!   stable [`Widget::path`], the raw geometry ([`Frame`]) and the solved
//!   [`Placement`] (see the layout model below).
//! - [`TextStyle`]: font style, size, case, alignment and spacing, each
//!   with its [`Provenance`]; [`TextSource`]: a fixed localization key, or
//!   the folded binding ([`TextExpr`]) with its number format.
//! - [`FontStyles`]: the font style records; resolve their alias to a face
//!   with [`sc_extract::FontConfig`].
//! - [`Styles`]: each style record's colours by [`ColorRole`]; a ship's
//!   MFD colours are its manufacturer's brand style.
//! - [`Canvases::hosted`]: the canvases a screen nests through canvas
//!   widgets, each with the rect it is laid out in.
//! - [`Surface`] and [`Camera`]: where a laid-out canvas lands on the
//!   player's screen, as boxes in screen pixels (the flight HUD's AR stage
//!   and ship HUD cards, from the data).
//!
//! What is **not** data: the values (runtime bindings), the layout of
//! auto-sized content, the flight HUD's runtime block row, and
//! head-tracking sway (see [`Surface`]).
//!
//! Canvases are keyed by record GUID. Their names and paths come from
//! [`sc_extract::RecordPaths`] (labels, never join keys).
//!
//! # Layout model
//!
//! Checked against the mining scan panel's measured rows (one fitted scale
//! reproduces them); the rest is the format read as written and is
//! **unverified** where noted.
//!
//! - **Absolute** (parent without a flex policy): the parent's box shrunk
//!   by its padding is the frame. A percent size is a fraction of that
//!   frame. The widget's pivot point sits at
//!   `frame.origin + anchor · frame.size + position + positionOffset`.
//! - **Flex** (parent with `BuildingBlocks_FlexContainer`): items that
//!   affect layout are placed in document order along the main axis, with
//!   their margins and the container's spacing (`columnSpacing` between
//!   side-by-side items, `rowSpacing` between stacked ones), wrapped into
//!   lines when the policy wraps. Item positions and anchors are ignored
//!   (unverified). An item whose size depends on runtime content stops the
//!   solve for every later item; on a single start-justified line it still
//!   gets its start point ([`Placement::Anchored`]).
//! - **Lists** (`BuildingBlocks_WidgetList` with a flex policy): the
//!   template is placed as the first instance, with the steps to the
//!   others; only `Start` justification and non-reversed directions are
//!   solved.
//! - **Nested canvases** ([`Canvases::hosted`]): a canvas widget lays out
//!   what it hosts at its own size; a card draws it into a texture in the
//!   world, which starts a new 2D screen.
//! - **Scale**: a widget's `scale` acts about its pivot point on the widget
//!   and everything inside it; its siblings keep their places. Placements
//!   are in canvas pixels with every scale applied ([`Layout::scale`]):
//!   the mining dashboards wrap their content in a `rootcontainer` scaled
//!   0.875 (Golem) / 0.85 (Hyun), the flight HUD's AR stage is 200 units
//!   at 0.0065 (`hud_ar_stage_probe`).
//! - Inactive widgets are laid out like active ones (unverified: Flash may
//!   collapse them).
//!
//! ```no_run
//! use sc_ui::{Canvases, FontStyles, Placement, RecordCollection, TextSource};
//!
//! # fn demo(store: &sc_extract::RecordStore, scan_panel: &sc_extract::Guid) {
//! let canvases = Canvases::build(store);
//! let fonts = FontStyles::build(store);
//! let canvas = canvases.get(scan_panel).expect("the scan panel");
//! let mass = canvas.by_path("Base/ScanResults/Mass_Holder/Mass_Result").expect("mass");
//! if let (Placement::Solved(rect), Some(style)) = (&mass.layout.placement, &mass.text) {
//!     let font = style.font_style.value.and_then(|g| fonts.get(&g));
//!     println!("{rect:?} {:?} px, font {:?}", style.px.value, font.map(|f| &f.alias));
//! }
//! if let Some(TextSource::Bound(expr)) = &mass.content {
//!     println!("{expr:?}");
//! }
//! # }
//! ```

mod color;
mod expr;
mod font;
mod layout;
mod model;
mod projection;
mod read;
mod style;
mod text;

use std::collections::{HashMap, HashSet};

use sc_extract::generated::{BuildingBlocks_Canvas, RecordLookup};
use sc_extract::{Guid, RecordStore};
use serde::{Deserialize, Serialize};
use tracing::debug;

pub use color::{ColorRole, Rgba, Style, Styles, StylesBuilder};
pub use expr::{Arithmetic, ColorSource, ColorValue, Comparison, Statement, ValueExpr};
pub use font::{FontStyle, FontStyles, FontStylesBuilder};
pub use model::{
    CanvasSizing, Curve, CurveAxis, Dim, Edges, Flex, FlexAlign, FlexDirection, FlexWrap, Frame,
    Layout, Placement, Rect, Repeat, SizeMode, Widget, WidgetId, WidgetKind,
};
pub use projection::{Camera, Surface};
pub use style::{PresetRule, TextFields};
pub use text::{
    Choice, HAlign, NumberFormat, Operand, Provenance, Styled, TextCase, TextExpr, TextPreset,
    TextSource, TextStyle, VAlign,
};

/// The canonical accessor trait (`get` / `iter` / `len` / `values`).
pub use sc_extract::RecordCollection;

/// One `BuildingBlocks_Canvas` record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    /// The record's GUID.
    pub guid: Guid,
    /// The design size in reference pixels (`size`), e.g. 1920×1080.
    pub size: [f32; 2],
    /// Every widget, roots first in document order. A widget's
    /// [`Widget::id`] is its index here.
    pub widgets: Vec<Widget>,
    /// Widgets declared in the canvas's library rather than its scene:
    /// list templates and their parts. Their roots have no parent.
    pub library: Vec<WidgetId>,
    /// The style record the canvas names (`style`), when it names one.
    pub style: Option<Guid>,
}

impl Canvas {
    /// A widget by id.
    pub fn widget(&self, id: WidgetId) -> Option<&Widget> {
        self.widgets.get(id.index())
    }

    /// A widget by its [`Widget::path`].
    pub fn by_path(&self, path: &str) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.path == path)
    }

    /// A widget's ancestors, nearest first.
    pub fn ancestors(&self, id: WidgetId) -> impl Iterator<Item = &Widget> + '_ {
        let mut next = self.widget(id).and_then(|w| w.parent);
        let mut steps = 0;
        std::iter::from_fn(move || {
            // Bounded: a malformed parent cycle ends the walk.
            steps += 1;
            let w = self.widget(next?).filter(|_| steps <= self.widgets.len())?;
            next = w.parent;
            Some(w)
        })
    }

    /// The scene's root widgets (library roots excluded).
    pub fn roots(&self) -> impl Iterator<Item = &Widget> + '_ {
        self.widgets
            .iter()
            .filter(|w| w.parent.is_none() && !self.library.contains(&w.id))
    }

    /// Solve the layout with the canvas laid out at `size` instead of its
    /// design size, as a canvas widget hosting it with
    /// [`CanvasSizing::Size`] does. Indexed like [`Canvas::widgets`].
    /// [`Widget::layout`] is this at [`Canvas::size`].
    pub fn layout(&self, size: [f32; 2]) -> Vec<Layout> {
        layout::solve(&self.widgets, &self.library, size)
    }
}

/// A canvas nested in another through canvas widgets
/// ([`Canvases::hosted`]).
///
/// Positions are in a *screen*: the 2D surface a reader fits its
/// projection to. That is the root canvas, until the chain passes through
/// a card ([`WidgetKind::Card`]): a card draws what it hosts into a texture
/// placed in the world (a ship's HUD root is a scene in metres holding
/// such cards), so the canvas drawn into it starts a screen of its own at
/// its design size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hosted {
    /// The nested canvas.
    pub canvas: Guid,
    /// The chain of canvas widgets from the root down to it: each hop's
    /// containing canvas and the widget hosting the next.
    pub via: Vec<(Guid, WidgetId)>,
    /// The canvas whose reference pixels [`Hosted::frame`] is in.
    pub screen: Guid,
    /// The rect it occupies on [`Hosted::screen`].
    pub frame: Rect,
    /// The size it is laid out at: the frame's size when hosted with
    /// [`CanvasSizing::Size`], its own design size when scaled or drawn
    /// into a card.
    pub layout_size: [f32; 2],
}

impl Hosted {
    /// Its layout in [`Hosted::screen`] pixels. Indexed like the nested
    /// canvas's [`Canvas::widgets`].
    pub fn layout(&self, canvases: &Canvases) -> Option<Vec<Layout>> {
        let canvas = canvases.get(&self.canvas)?;
        let sx = self.frame.w / self.layout_size[0].max(f32::EPSILON);
        let sy = self.frame.h / self.layout_size[1].max(f32::EPSILON);
        let (fx, fy) = (self.frame.x, self.frame.y);
        let placement = |p: Placement| match p {
            Placement::Solved(r) => {
                Placement::Solved(Rect::new(fx + r.x * sx, fy + r.y * sy, r.w * sx, r.h * sy))
            }
            Placement::Anchored { point, pivot, size } => Placement::Anchored {
                point: [fx + point[0] * sx, fy + point[1] * sy],
                pivot,
                size: [size[0].map(|w| w * sx), size[1].map(|h| h * sy)],
            },
            Placement::Runtime => Placement::Runtime,
        };
        Some(
            canvas
                .layout(self.layout_size)
                .into_iter()
                .map(|l| Layout {
                    placement: placement(l.placement),
                    repeat: l.repeat.map(|r| Repeat {
                        step: [r.step[0] * sx, r.step[1] * sy],
                        line_step: [r.line_step[0] * sx, r.line_step[1] * sy],
                        ..r
                    }),
                    scale: [l.scale[0] * sx, l.scale[1] * sy],
                })
                .collect(),
        )
    }
}

/// Every `BuildingBlocks_Canvas` record, by GUID.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Canvases {
    by_guid: HashMap<Guid, Canvas>,
}

impl Canvases {
    /// An empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read every canvas record.
    pub fn build(store: &RecordStore) -> Self {
        let mut canvases = Self::new();
        for (&guid, &handle) in &store.records.multi_feature.building_blocks_canvas {
            if let Some(c) = handle.get(&store.pools) {
                canvases.insert(project_one(guid, c, store));
            }
        }
        canvases
    }

    /// Insert or replace a canvas.
    pub fn insert(&mut self, canvas: Canvas) {
        self.by_guid.insert(canvas.guid, canvas);
    }

    /// Every canvas nested in `root` through canvas widgets whose rect the
    /// data decides, depth first. The root itself is not listed. Hosts
    /// inside list templates are skipped (one frame per instance).
    pub fn hosted(&self, root: &Guid) -> Vec<Hosted> {
        let mut out = Vec::new();
        let Some(canvas) = self.get(root) else {
            return out;
        };
        let start = Hosted {
            canvas: *root,
            via: Vec::new(),
            screen: *root,
            frame: Rect::new(0.0, 0.0, canvas.size[0], canvas.size[1]),
            layout_size: canvas.size,
        };
        let mut stack = vec![start];
        while let Some(host) = stack.pop() {
            let Some(canvas) = self.get(&host.canvas) else {
                continue;
            };
            let Some(layouts) = host.layout(self) else {
                continue;
            };
            let mut nested = Vec::new();
            for (w, l) in canvas.widgets.iter().zip(layouts) {
                let scale = l.scale;
                let WidgetKind::Canvas {
                    canvas: Some(inner),
                    sizing,
                } = &w.kind
                else {
                    continue;
                };
                let (Placement::Solved(frame), None) = (l.placement, l.repeat) else {
                    continue;
                };
                // A canvas never hosts one already on its chain.
                let on_chain = *inner == host.canvas || host.via.iter().any(|(g, _)| g == inner);
                if on_chain {
                    continue;
                }
                let Some(inner_canvas) = self.get(inner) else {
                    continue;
                };
                let mut via = host.via.clone();
                via.push((host.canvas, w.id));
                let in_card = canvas
                    .ancestors(w.id)
                    .any(|a| matches!(a.kind, WidgetKind::Card));
                let full = Rect::new(0.0, 0.0, inner_canvas.size[0], inner_canvas.size[1]);
                let (screen, frame, layout_size) = match (in_card, sizing) {
                    (true, _) => (*inner, full, inner_canvas.size),
                    // Laid out at the host's own size, drawn at its scale.
                    (false, CanvasSizing::Size) => (
                        host.screen,
                        frame,
                        [
                            frame.w / scale[0].abs().max(f32::EPSILON),
                            frame.h / scale[1].abs().max(f32::EPSILON),
                        ],
                    ),
                    (false, _) => (host.screen, frame, inner_canvas.size),
                };
                nested.push(Hosted {
                    canvas: *inner,
                    via,
                    screen,
                    frame,
                    layout_size,
                });
            }
            for h in nested.into_iter().rev() {
                out.push(h.clone());
                stack.push(h);
            }
        }
        out
    }
}

impl sc_extract::RecordCollection for Canvases {
    type Item = Canvas;

    fn get(&self, guid: &Guid) -> Option<&Canvas> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Canvas)> + '_ {
        self.by_guid.iter()
    }
}

/// Project one canvas record. Shared by [`Canvases::build`] and
/// [`CanvasesBuilder`].
fn project_one(guid: Guid, c: &BuildingBlocks_Canvas, store: &RecordStore) -> Canvas {
    let pools = &store.pools;
    let size = c
        .size
        .and_then(|h| h.get(pools))
        .map_or([0.0; 2], |v| [v.x, v.y]);

    // Read the scene, then the library, dropping repeats.
    let mut raws = Vec::new();
    let mut in_library = Vec::new();
    let mut seen = HashSet::new();
    for (ptrs, library) in [(&c.scene, false), (&c.library, true)] {
        for ptr in ptrs {
            let Some(raw) = read::read_widget(ptr, store) else {
                debug!(%guid, "unreadable widget pointer");
                continue;
            };
            if seen.insert(raw.key) {
                raws.push(raw);
                in_library.push(library);
            }
        }
    }
    let ids: HashMap<read::NodeKey, WidgetId> = raws
        .iter()
        .enumerate()
        .map(|(i, r)| (r.key, WidgetId(i as u32)))
        .collect();
    let mut bindings = read::text_bindings(&c.operations, pools);
    let mut fills = read::color_bindings(&c.operations, store);

    let mut widgets: Vec<Widget> = raws
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let kind = match r.kind {
                read::RawKind::Done(k) => k,
                read::RawKind::List {
                    template,
                    array_variable,
                } => WidgetKind::List {
                    template: template.and_then(|k| ids.get(&k).copied()),
                    array_variable,
                },
            };
            let content = match bindings.remove(&r.key) {
                Some(expr) => Some(TextSource::Bound(expr)),
                None => r.content,
            };
            Widget {
                id: WidgetId(i as u32),
                path: String::new(),
                name: r.name,
                parent: r.parent.and_then(|k| ids.get(&k).copied()),
                children: Vec::new(),
                kind,
                active: r.active,
                affects_layout: r.affects_layout,
                layer: r.layer,
                alpha: r.alpha,
                frame: r.frame,
                flex: r.flex,
                curve: r.curve,
                fill: fills.remove(&r.key),
                style_tags: r.style_tags,
                text: r.text,
                content,
                layout: Layout {
                    placement: Placement::Runtime,
                    repeat: None,
                    scale: [1.0, 1.0],
                },
            }
        })
        .collect();

    // Children in document order.
    for i in 0..widgets.len() {
        if let Some(p) = widgets[i].parent
            && p.index() != i
        {
            widgets[p.index()].children.push(WidgetId(i as u32));
        }
    }
    assign_paths(&mut widgets);

    let library: Vec<WidgetId> = in_library
        .iter()
        .enumerate()
        .filter(|(_, lib)| **lib)
        .map(|(i, _)| WidgetId(i as u32))
        .collect();
    let layouts = layout::solve(&widgets, &library, size);
    for (w, l) in widgets.iter_mut().zip(layouts) {
        w.layout = l;
    }

    Canvas {
        guid,
        size,
        widgets,
        library,
        style: c.style,
    }
}

/// Give every widget its path: parent path + `/` + name, with the sibling
/// index on names repeated among siblings and `_` for no name.
fn assign_paths(widgets: &mut [Widget]) {
    let segments = |ids: &[WidgetId], widgets: &[Widget]| -> Vec<(WidgetId, String)> {
        let mut count: HashMap<&str, usize> = HashMap::new();
        for id in ids {
            *count.entry(widgets[id.index()].name.as_str()).or_default() += 1;
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        ids.iter()
            .map(|id| {
                let name = widgets[id.index()].name.as_str();
                let base = if name.is_empty() { "_" } else { name };
                let k = seen.entry(name).or_default();
                let seg = if count[name] > 1 {
                    format!("{base}[{k}]")
                } else {
                    base.to_string()
                };
                *k += 1;
                (*id, seg)
            })
            .collect()
    };

    let roots: Vec<WidgetId> = widgets
        .iter()
        .filter(|w| w.parent.is_none())
        .map(|w| w.id)
        .collect();
    let mut stack: Vec<(WidgetId, String)> = segments(&roots, widgets);
    let mut assigned = vec![false; widgets.len()];
    while let Some((id, path)) = stack.pop() {
        if std::mem::replace(&mut assigned[id.index()], true) {
            continue; // a parent cycle
        }
        let children = widgets[id.index()].children.clone();
        for (child, seg) in segments(&children, widgets) {
            stack.push((child, format!("{path}/{seg}")));
        }
        widgets[id.index()].path = path;
    }
}

/// [`sc_extract::RecordVisitor`] building [`Canvases`] in a bundled walk.
#[derive(Default)]
pub struct CanvasesBuilder {
    inner: Canvases,
}

impl sc_extract::RecordVisitor for CanvasesBuilder {
    type Output = Canvases;

    fn interest(&self) -> sc_extract::Interest {
        sc_extract::Interest::Types(&["BuildingBlocks_Canvas"])
    }

    fn visit(&mut self, item: sc_extract::VisitItem<'_>) {
        let store = item.store;
        let Some(handle) = BuildingBlocks_Canvas::lookup(&store.records, &item.guid) else {
            return;
        };
        if let Some(c) = handle.get(&store.pools) {
            self.inner.insert(project_one(item.guid, c, store));
        }
    }

    fn finish(self) -> Canvases {
        self.inner
    }
}
