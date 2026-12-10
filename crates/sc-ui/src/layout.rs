//! The static layout solve; the model is documented on the crate
//! (`# Layout model`).

use crate::model::{
    Dim, Edges, Flex, FlexAlign, FlexDirection, FlexWrap, Layout, Placement, Rect, Repeat,
    SizeMode, Widget, WidgetId, WidgetKind,
};

/// Solve every widget of a canvas laid out at `size`.
pub(crate) fn solve(widgets: &[Widget], library: &[WidgetId], size: [f32; 2]) -> Vec<Layout> {
    let mut solver = Solver {
        widgets,
        out: vec![
            Layout {
                placement: Placement::Runtime,
                repeat: None,
                scale: [1.0, 1.0],
            };
            widgets.len()
        ],
        done: vec![false; widgets.len()],
    };
    let canvas = Rect::new(0.0, 0.0, size[0], size[1]);
    for w in widgets {
        if w.parent.is_none() && !library.contains(&w.id) {
            let placement = absolute(w, canvas);
            solver.subtree(w.id, placement, None, Xf::IDENTITY);
        }
    }
    solver.out
}

struct Solver<'a> {
    widgets: &'a [Widget],
    out: Vec<Layout>,
    done: Vec<bool>,
}

impl Solver<'_> {
    /// Lay out `id` at `placement` (in its parent's own, unscaled
    /// coordinates) under `xf`, the parent's coordinates → canvas pixels.
    /// `repeat` is already in canvas pixels.
    fn subtree(&mut self, id: WidgetId, placement: Placement, repeat: Option<Repeat>, xf: Xf) {
        let i = id.index();
        if self.done[i] {
            return; // a cycle or a template reached twice
        }
        self.done[i] = true;
        let w = &self.widgets[i];
        let rect = placement.rect();
        // The widget's scale acts about its pivot point, on itself and
        // everything inside it; its siblings do not move.
        let pivot_point = match &placement {
            Placement::Solved(r) => {
                Some([r.x + w.frame.pivot[0] * r.w, r.y + w.frame.pivot[1] * r.h])
            }
            Placement::Anchored { point, .. } => Some(*point),
            Placement::Runtime => None,
        };
        let inner_xf = pivot_point.map_or(xf, |p| xf.scaled_about(p, w.frame.scale));
        self.out[i] = Layout {
            placement: inner_xf.placement(&placement),
            repeat,
            scale: inner_xf.s,
        };

        let children = w.children.clone();
        let Some(rect) = rect else {
            for c in children {
                self.subtree(c, Placement::Runtime, None, inner_xf);
            }
            return;
        };
        let inner = shrink(rect, w.frame.padding);

        // Children: flex items through the policy, the rest absolute.
        let mut placed: Vec<(WidgetId, Placement)> = Vec::new();
        match &w.flex {
            Some(flex) if !matches!(w.kind, WidgetKind::List { .. }) => {
                let items: Vec<&Widget> = children
                    .iter()
                    .map(|c| &self.widgets[c.index()])
                    .filter(|c| c.affects_layout)
                    .collect();
                for (item, p) in items.iter().zip(flex_items(inner, flex, &items)) {
                    placed.push((item.id, p));
                }
                for c in &children {
                    let cw = &self.widgets[c.index()];
                    if !cw.affects_layout {
                        placed.push((*c, absolute(cw, inner)));
                    }
                }
            }
            _ => {
                for c in &children {
                    placed.push((*c, absolute(&self.widgets[c.index()], inner)));
                }
            }
        }
        for (c, p) in placed {
            self.subtree(c, p, repeat, inner_xf);
        }

        // A list solved outside any other list: lay out its template.
        if let (
            WidgetKind::List {
                template: Some(t), ..
            },
            Some(flex),
            None,
        ) = (&w.kind, &w.flex, repeat)
        {
            let t = *t;
            match list_first(id, inner, flex, &self.widgets[t.index()]) {
                Some((first, r)) => {
                    let r = Repeat {
                        step: inner_xf.vector(r.step),
                        line_step: inner_xf.vector(r.line_step),
                        ..r
                    };
                    self.subtree(t, Placement::Solved(first), Some(r), inner_xf)
                }
                None => self.subtree(t, Placement::Runtime, None, inner_xf),
            }
        }
    }
}

/// An axis-aligned map from a widget's own coordinates to canvas pixels:
/// `p ↦ t + s·p`, the composed `scale`s of its ancestors.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Xf {
    s: [f32; 2],
    t: [f32; 2],
}

impl Xf {
    const IDENTITY: Self = Self {
        s: [1.0, 1.0],
        t: [0.0, 0.0],
    };

    fn point(&self, p: [f32; 2]) -> [f32; 2] {
        [self.t[0] + self.s[0] * p[0], self.t[1] + self.s[1] * p[1]]
    }

    fn vector(&self, v: [f32; 2]) -> [f32; 2] {
        [self.s[0] * v[0], self.s[1] * v[1]]
    }

    /// A rect mapped, kept with a positive size when a scale flips it.
    fn rect(&self, r: Rect) -> Rect {
        let [x, y] = self.point([r.x, r.y]);
        let [w, h] = self.vector([r.w, r.h]);
        Rect::new(x.min(x + w), y.min(y + h), w.abs(), h.abs())
    }

    fn placement(&self, p: &Placement) -> Placement {
        match p {
            Placement::Solved(r) => Placement::Solved(self.rect(*r)),
            Placement::Anchored { point, pivot, size } => Placement::Anchored {
                point: self.point(*point),
                pivot: *pivot,
                size: [
                    size[0].map(|w| (w * self.s[0]).abs()),
                    size[1].map(|h| (h * self.s[1]).abs()),
                ],
            },
            Placement::Runtime => Placement::Runtime,
        }
    }

    /// `self` after scaling by `k` about `pivot` (in the coordinates `self`
    /// maps from).
    fn scaled_about(&self, pivot: [f32; 2], k: [f32; 2]) -> Self {
        Self {
            s: [self.s[0] * k[0], self.s[1] * k[1]],
            t: self.point([pivot[0] * (1.0 - k[0]), pivot[1] * (1.0 - k[1])]),
        }
    }
}

/// A widget's width and height in a parent `frame`, each when the data
/// decides it. `PercentOfWidth` / `PercentOfHeight` are a fraction of the
/// widget's own other axis (an aspect lock): the vehicle AR stage's
/// `base_Transform` sizes its height 0.77 of its own width under a 0 × 0
/// parent. Naming the axis being sized, they fall back to the parent's.
fn size(f: &crate::model::Frame, frame: Rect) -> (Option<f32>, Option<f32>) {
    let base = |d: &Dim, along_width: bool| match d.mode {
        SizeMode::Fixed => Some(d.value),
        SizeMode::Percent => Some(d.value * if along_width { frame.w } else { frame.h }),
        SizeMode::PercentOfWidth if along_width => Some(d.value * frame.w),
        SizeMode::PercentOfHeight if !along_width => Some(d.value * frame.h),
        _ => None,
    };
    let (w, h) = (base(&f.width, true), base(&f.height, false));
    let w = w.or_else(|| match f.width.mode {
        SizeMode::PercentOfHeight => h.map(|h| f.width.value * h),
        _ => None,
    });
    let h = h.or_else(|| match f.height.mode {
        SizeMode::PercentOfWidth => w.map(|w| f.height.value * w),
        _ => None,
    });
    (w, h)
}

fn shrink(r: Rect, e: Edges) -> Rect {
    Rect::new(
        r.x + e.left,
        r.y + e.top,
        r.w - e.left - e.right,
        r.h - e.top - e.bottom,
    )
}

/// Place a widget in its parent's frame by anchor, pivot and position.
fn absolute(w: &Widget, frame: Rect) -> Placement {
    let f = &w.frame;
    let point = [
        frame.x + f.anchor[0] * frame.w + f.position[0] + f.position_offset[0],
        frame.y + f.anchor[1] * frame.h + f.position[1] + f.position_offset[1],
    ];
    let (width, height) = size(f, frame);
    match (width, height) {
        (Some(w), Some(h)) => Placement::Solved(Rect::new(
            point[0] - f.pivot[0] * w,
            point[1] - f.pivot[1] * h,
            w,
            h,
        )),
        (w, h) => Placement::Anchored {
            point,
            pivot: f.pivot,
            size: [w, h],
        },
    }
}

/// The first instance of a list's template and how the list steps from it.
fn list_first(
    list: WidgetId,
    inner: Rect,
    flex: &Flex,
    template: &Widget,
) -> Option<(Rect, Repeat)> {
    if flex.justify != FlexAlign::Start {
        return None;
    }
    let (w, h) = size(&template.frame, inner);
    let (w, h) = (w?, h?);
    let m = template.frame.margin;
    let first = Rect::new(inner.x + m.left, inner.y + m.top, w, h);
    let outer_w = w + m.left + m.right;
    let outer_h = h + m.top + m.bottom;
    let wraps = matches!(flex.wrap, FlexWrap::Wrap);
    match flex.direction {
        FlexDirection::Row => {
            let gap = flex.column_spacing;
            Some((
                first,
                Repeat {
                    list,
                    step: [outer_w + gap, 0.0],
                    per_line: wraps.then(|| per_line(inner.w, outer_w, gap)),
                    line_step: [0.0, outer_h + flex.row_spacing],
                },
            ))
        }
        FlexDirection::Column => {
            let gap = flex.row_spacing;
            Some((
                first,
                Repeat {
                    list,
                    step: [0.0, outer_h + gap],
                    per_line: wraps.then(|| per_line(inner.h, outer_h, gap)),
                    line_step: [outer_w + flex.column_spacing, 0.0],
                },
            ))
        }
        _ => None,
    }
}

/// Items of main-axis length `item` (gap between them) fitting in `space`;
/// at least one, as a flex line always holds its first item.
fn per_line(space: f32, item: f32, gap: f32) -> u32 {
    if item + gap <= 0.0 {
        return 1;
    }
    (((space + gap) / (item + gap)).floor() as u32).max(1)
}

/// Place a flex container's items. The first item whose size depends on
/// runtime content still gets its start point when it would sit on a
/// single, start-justified line ([`Placement::Anchored`]); everything the
/// data does not decide is [`Placement::Runtime`].
fn flex_items(inner: Rect, flex: &Flex, items: &[&Widget]) -> Vec<Placement> {
    let mut out = vec![Placement::Runtime; items.len()];
    let row = match flex.direction {
        FlexDirection::Row => true,
        FlexDirection::Column => false,
        _ => return out,
    };
    let (main_len, cross_len) = if row {
        (inner.w, inner.h)
    } else {
        (inner.h, inner.w)
    };
    let (main_gap, cross_gap) = if row {
        (flex.column_spacing, flex.row_spacing)
    } else {
        (flex.row_spacing, flex.column_spacing)
    };
    let wraps = matches!(flex.wrap, FlexWrap::Wrap);

    // Outer sizes (margins included) along main and cross, while known.
    let mut sizes = Vec::new();
    for item in items {
        let (Some(w), Some(h)) = size(&item.frame, inner) else {
            break;
        };
        let m = item.frame.margin;
        let (main, cross) = if row {
            (w + m.left + m.right, h + m.top + m.bottom)
        } else {
            (h + m.top + m.bottom, w + m.left + m.right)
        };
        sizes.push((w, h, main, cross));
    }
    let all_known = sizes.len() == items.len();
    if !all_known && flex.justify != FlexAlign::Start {
        return out;
    }

    // Break into lines.
    let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    for (i, s) in sizes.iter().enumerate() {
        let add = if i == start { s.2 } else { main_gap + s.2 };
        if wraps && i > start && used + add > main_len {
            lines.push(start..i);
            start = i;
            used = s.2;
        } else {
            used += add;
        }
    }
    if start < sizes.len() {
        lines.push(start..sizes.len());
    }
    if lines.len() > 1 && flex.cross_justify != FlexAlign::Start && all_known {
        // Multi-line cross distribution is not modelled.
        return out;
    }

    let mut cross_at = 0.0;
    let mut next_main = 0.0;
    for line in lines {
        let line_items = &sizes[line.clone()];
        let used: f32 = line_items.iter().map(|s| s.2).sum::<f32>()
            + main_gap * (line_items.len().saturating_sub(1)) as f32;
        let free = (main_len - used).max(0.0);
        let n = line_items.len() as f32;
        let (lead, between) = match flex.justify {
            FlexAlign::Start | FlexAlign::Stretch => (0.0, main_gap),
            FlexAlign::End => (free, main_gap),
            FlexAlign::Center => (free / 2.0, main_gap),
            FlexAlign::SpaceBetween if n > 1.0 => (0.0, main_gap + free / (n - 1.0)),
            FlexAlign::SpaceBetween => (0.0, main_gap),
            FlexAlign::SpaceAround => (free / (2.0 * n), main_gap + free / n),
            FlexAlign::SpaceEvenly => (free / (n + 1.0), main_gap + free / (n + 1.0)),
            FlexAlign::Unrecognized(_) => return vec![Placement::Runtime; items.len()],
        };
        let line_cross = if wraps {
            line_items.iter().map(|s| s.3).fold(0.0, f32::max)
        } else {
            cross_len
        };
        let mut main_at = lead;
        for (k, s) in line_items.iter().enumerate() {
            let idx = line.start + k;
            let m = items[idx].frame.margin;
            let cross_off = match flex.align_items {
                FlexAlign::End => line_cross - s.3,
                FlexAlign::Center => (line_cross - s.3) / 2.0,
                _ => 0.0,
            };
            let (x, y) = if row {
                (
                    inner.x + main_at + m.left,
                    inner.y + cross_at + cross_off + m.top,
                )
            } else {
                (
                    inner.x + cross_at + cross_off + m.left,
                    inner.y + main_at + m.top,
                )
            };
            out[idx] = Placement::Solved(Rect::new(x, y, s.0, s.1));
            main_at += s.2 + between;
        }
        next_main = main_at;
        cross_at += line_cross + cross_gap;
    }

    // The first runtime-sized item on a single start-justified line: its
    // start point follows the items before it.
    if let Some(item) = items.get(sizes.len())
        && !wraps
        && flex.justify == FlexAlign::Start
    {
        let m = item.frame.margin;
        let (cross_pos, cross_pivot) = match flex.align_items {
            FlexAlign::End => (cross_len, 1.0),
            FlexAlign::Center => (cross_len / 2.0, 0.5),
            _ => (0.0, 0.0),
        };
        let (w, h) = size(&item.frame, inner);
        let (point, pivot) = if row {
            (
                [inner.x + next_main + m.left, inner.y + cross_pos + m.top],
                [0.0, cross_pivot],
            )
        } else {
            (
                [inner.x + cross_pos + m.left, inner.y + next_main + m.top],
                [cross_pivot, 0.0],
            )
        };
        out[sizes.len()] = Placement::Anchored {
            point,
            pivot,
            size: [w, h],
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Frame;

    fn widget(id: u32, parent: Option<u32>, frame: Frame) -> Widget {
        Widget {
            id: WidgetId(id),
            path: String::new(),
            name: String::new(),
            parent: parent.map(WidgetId),
            children: Vec::new(),
            kind: WidgetKind::Display,
            active: true,
            affects_layout: true,
            layer: 0,
            alpha: 1.0,
            frame,
            flex: None,
            curve: None,
            fill: None,
            style_tags: Vec::new(),
            text: None,
            content: None,
            layout: Layout {
                placement: Placement::Runtime,
                repeat: None,
                scale: [1.0, 1.0],
            },
        }
    }

    fn fixed(w: f32, h: f32) -> Frame {
        Frame {
            width: Dim {
                value: w,
                mode: SizeMode::Fixed,
            },
            height: Dim {
                value: h,
                mode: SizeMode::Fixed,
            },
            ..Frame::default()
        }
    }

    #[test]
    fn anchor_pivot_and_percent() {
        // A 300x450 root hung at the canvas's left middle, a full-width
        // 32 px row inside it: the scan panel's Base and Mass_Holder.
        let mut root = widget(0, None, fixed(300.0, 450.0));
        root.frame.anchor = [0.0, 0.5];
        root.frame.pivot = [0.0, 0.5];
        root.children = vec![WidgetId(1)];
        let mut row = widget(1, Some(0), fixed(0.0, 32.0));
        row.frame.width = Dim {
            value: 1.0,
            mode: SizeMode::Percent,
        };
        row.frame.position = [3.0, 103.0];
        let out = solve(&[root, row], &[], [1920.0, 1080.0]);
        assert_eq!(
            out[0].placement,
            Placement::Solved(Rect::new(0.0, 315.0, 300.0, 450.0))
        );
        assert_eq!(
            out[1].placement,
            Placement::Solved(Rect::new(3.0, 418.0, 300.0, 32.0))
        );
    }

    #[test]
    fn auto_size_is_anchored() {
        let mut root = widget(0, None, fixed(100.0, 100.0));
        root.children = vec![WidgetId(1)];
        let mut text = widget(1, Some(0), fixed(0.0, 25.0));
        text.frame.width.mode = SizeMode::Auto;
        text.frame.anchor = [1.0, 0.0];
        text.frame.pivot = [1.0, 0.0];
        let out = solve(&[root, text], &[], [100.0, 100.0]);
        assert_eq!(
            out[1].placement,
            Placement::Anchored {
                point: [100.0, 0.0],
                pivot: [1.0, 0.0],
                size: [None, Some(25.0)],
            }
        );
    }

    #[test]
    fn wrapping_list_steps_by_rows() {
        // The composition list: 280 wide, Row + Wrap, rowSpacing 5, a
        // full-width 20 px template → one item per line, 25 px apart.
        let mut list = widget(0, None, fixed(280.0, 140.0));
        list.frame.position = [3.0, 320.0];
        list.kind = WidgetKind::List {
            template: Some(WidgetId(1)),
            array_variable: "depositComposition".into(),
        };
        list.flex = Some(Flex {
            direction: FlexDirection::Row,
            wrap: FlexWrap::Wrap,
            justify: FlexAlign::Start,
            cross_justify: FlexAlign::Start,
            align_items: FlexAlign::Start,
            column_spacing: 0.0,
            row_spacing: 5.0,
        });
        // The template is itself a flex row whose first item, the
        // percentage, is as wide as its runtime text.
        let mut template = widget(1, None, fixed(0.0, 20.0));
        template.frame.width = Dim {
            value: 1.0,
            mode: SizeMode::Percent,
        };
        template.flex = Some(Flex {
            direction: FlexDirection::Row,
            wrap: FlexWrap::NoWrap,
            justify: FlexAlign::Start,
            cross_justify: FlexAlign::Start,
            align_items: FlexAlign::Start,
            column_spacing: 0.0,
            row_spacing: 0.0,
        });
        template.children = vec![WidgetId(2)];
        let mut amount = widget(2, Some(1), fixed(0.0, 25.0));
        amount.frame.width.mode = SizeMode::Auto;
        let out = solve(&[list, template, amount], &[WidgetId(1)], [1920.0, 1080.0]);
        assert_eq!(
            out[1].instance(0),
            Placement::Solved(Rect::new(3.0, 320.0, 280.0, 20.0))
        );
        assert_eq!(
            out[1].instance(2),
            Placement::Solved(Rect::new(3.0, 370.0, 280.0, 20.0))
        );
        // The third row's percentage starts at that row's left edge.
        assert_eq!(
            out[2].instance(2),
            Placement::Anchored {
                point: [3.0, 370.0],
                pivot: [0.0, 0.0],
                size: [None, Some(25.0)],
            }
        );
    }

    #[test]
    fn flex_row_centres_items() {
        let mut row = widget(0, None, fixed(100.0, 20.0));
        row.flex = Some(Flex {
            direction: FlexDirection::Row,
            wrap: FlexWrap::NoWrap,
            justify: FlexAlign::Center,
            cross_justify: FlexAlign::Start,
            align_items: FlexAlign::Center,
            column_spacing: 10.0,
            row_spacing: 0.0,
        });
        row.children = vec![WidgetId(1), WidgetId(2)];
        let a = widget(1, Some(0), fixed(20.0, 10.0));
        let b = widget(2, Some(0), fixed(30.0, 20.0));
        let out = solve(&[row, a, b], &[], [100.0, 20.0]);
        // used = 20 + 10 + 30 = 60, free 40 → lead 20.
        assert_eq!(
            out[1].placement,
            Placement::Solved(Rect::new(20.0, 5.0, 20.0, 10.0))
        );
        assert_eq!(
            out[2].placement,
            Placement::Solved(Rect::new(50.0, 0.0, 30.0, 20.0))
        );
    }
}
