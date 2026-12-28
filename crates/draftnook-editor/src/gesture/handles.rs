//! On-canvas direct manipulation handles: corner-radius dots and auto-layout padding/gap bars.

use draftnook_doc::kurbo::{Line, Point, Rect, Vec2};
use draftnook_doc::{AutoLayout, Direction, Gap, NodeId, NodeKind, Op, Prop};

use super::{Action, Gesture};
use crate::Editor;
use crate::layout::resize::turned;

/// Minimum screen-space size of a layer to show inset corner-radius dots.
const MIN_CORNER_BOX: f64 = 36.0;
/// Minimum screen-space size of an auto-layout frame to show padding/gap handles.
const MIN_LAYOUT_BOX: f64 = 48.0;
/// Screen-space hit radius around a corner-radius dot.
const CORNER_REACH: f64 = 7.0;
/// Screen-space hit distance from a padding or gap handle bar.
const BAR_REACH: f64 = 6.0;
/// Half-length of a padding/gap drag bar in screen pixels.
const BAR_HALF_LENGTH: f64 = 7.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CornerHandle {
    pub index: usize,
    /// Page-space center of the circular corner-radius handle.
    pub position: Point,
    pub radius: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaddingHandle {
    /// 0 = top, 1 = right, 2 = bottom, 3 = left.
    pub side: usize,
    /// Shaded padding area in page coordinates (4 polygon corners).
    pub zone: [Point; 4],
    /// Drag bar in page coordinates.
    pub bar: Line,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GapHandle {
    /// Shaded gap area in page coordinates (4 polygon corners).
    pub zone: [Point; 4],
    /// Drag bar in page coordinates.
    pub bar: Line,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutHandles {
    pub padding: Vec<PaddingHandle>,
    pub gaps: Vec<GapHandle>,
}

impl Editor {
    /// Four inset corner-radius drag dots for a single selected unlocked rectangle or frame.
    pub fn corner_handles(&self) -> Vec<CornerHandle> {
        if self.dev_mode
            || self.is_typing()
            || !self.tool.selects()
            || self.path_edit.is_some()
            || self.cropping.is_some()
        {
            return vec![];
        }
        let Some((id, item, radii)) = self.corner_target() else {
            return vec![];
        };
        let zoom = self.view.zoom();
        if item.size.width * zoom < MIN_CORNER_BOX || item.size.height * zoom < MIN_CORNER_BOX {
            return vec![];
        }
        let _ = id;
        let (w, h) = (item.size.width, item.size.height);
        let max_r = (w.min(h) / 2.0).max(0.0);
        let min_inset = (12.0 / zoom).min(max_r * 0.75);
        let corners = [
            (Point::new(0.0, 0.0), Vec2::new(1.0, 1.0)),
            (Point::new(w, 0.0), Vec2::new(-1.0, 1.0)),
            (Point::new(w, h), Vec2::new(-1.0, -1.0)),
            (Point::new(0.0, h), Vec2::new(1.0, -1.0)),
        ];
        corners
            .into_iter()
            .enumerate()
            .map(|(index, (corner, inward))| {
                let radius = radii[index].clamp(0.0, max_r);
                let inset = radius.max(min_inset).min(max_r);
                let local = corner + inward * inset;
                CornerHandle {
                    index,
                    position: item.transform * local,
                    radius,
                }
            })
            .collect()
    }

    /// Live corner radius pill position and value while dragging a corner-radius dot.
    pub fn active_corner_radius(&self) -> Option<(Point, f64)> {
        let gesture = self.gesture.as_ref()?;
        let Action::CornerRadius { corner, .. } = gesture.action else {
            return None;
        };
        let handle = self
            .corner_handles()
            .into_iter()
            .find(|handle| handle.index == corner)?;
        Some((handle.position, handle.radius))
    }

    /// On-canvas padding and gap handles for a single selected auto-layout frame.
    pub fn layout_handles(&self) -> Option<LayoutHandles> {
        if self.dev_mode
            || self.is_typing()
            || !self.tool.selects()
            || self.path_edit.is_some()
            || self.cropping.is_some()
        {
            return None;
        }
        let (id, item, layout) = self.layout_target()?;
        let zoom = self.view.zoom();
        let (w, h) = (item.size.width, item.size.height);
        if w * zoom < MIN_LAYOUT_BOX || h * zoom < MIN_LAYOUT_BOX {
            return None;
        }
        let half = (BAR_HALF_LENGTH / zoom).min(w.min(h) * 0.2);
        let min_inset = 10.0 / zoom;
        let [top, right, bottom, left] = layout.padding;

        let make_zone = |rect: Rect| -> [Point; 4] {
            [
                item.transform * Point::new(rect.x0, rect.y0),
                item.transform * Point::new(rect.x1, rect.y0),
                item.transform * Point::new(rect.x1, rect.y1),
                item.transform * Point::new(rect.x0, rect.y1),
            ]
        };
        let make_bar = |p0: Point, p1: Point| Line::new(item.transform * p0, item.transform * p1);

        let top_y = (top / 2.0).max(min_inset).min(h * 0.25);
        let right_x = (w - (right / 2.0).max(min_inset)).max(w * 0.75);
        let bottom_y = (h - (bottom / 2.0).max(min_inset)).max(h * 0.75);
        let left_x = (left / 2.0).max(min_inset).min(w * 0.25);

        let padding = vec![
            PaddingHandle {
                side: 0,
                zone: make_zone(Rect::new(0.0, 0.0, w, top.clamp(0.0, h))),
                bar: make_bar(
                    Point::new(w / 2.0 - half, top_y),
                    Point::new(w / 2.0 + half, top_y),
                ),
                value: top,
            },
            PaddingHandle {
                side: 1,
                zone: make_zone(Rect::new((w - right).clamp(0.0, w), 0.0, w, h)),
                bar: make_bar(
                    Point::new(right_x, h / 2.0 - half),
                    Point::new(right_x, h / 2.0 + half),
                ),
                value: right,
            },
            PaddingHandle {
                side: 2,
                zone: make_zone(Rect::new(0.0, (h - bottom).clamp(0.0, h), w, h)),
                bar: make_bar(
                    Point::new(w / 2.0 - half, bottom_y),
                    Point::new(w / 2.0 + half, bottom_y),
                ),
                value: bottom,
            },
            PaddingHandle {
                side: 3,
                zone: make_zone(Rect::new(0.0, 0.0, left.clamp(0.0, w), h)),
                bar: make_bar(
                    Point::new(left_x, h / 2.0 - half),
                    Point::new(left_x, h / 2.0 + half),
                ),
                value: left,
            },
        ];

        let mut gaps = vec![];
        if let Gap::Fixed(gap) = layout.gap
            && layout.wrap.is_none()
            && let Some(node) = self.document.node(id)
        {
            let to_local = item.transform.inverse();
            let child_rects: Vec<Rect> = node
                .children
                .iter()
                .filter_map(|child| {
                    let child_node = self.document.node(*child)?;
                    if !child_node.visible {
                        return None;
                    }
                    let child_item = self.scene().item(*child)?;
                    let rect = (to_local * child_item.transform)
                        .transform_rect_bbox(child_item.size.to_rect());
                    Some(rect)
                })
                .collect();
            for pair in child_rects.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                match layout.direction {
                    Direction::Row => {
                        let x0 = a.x1.min(b.x0);
                        let x1 = a.x1.max(b.x0);
                        let y0 = a.y0.min(b.y0);
                        let y1 = a.y1.max(b.y1);
                        let mid_x = (x0 + x1) / 2.0;
                        let mid_y = (y0 + y1) / 2.0;
                        let h_bar = half.min((y1 - y0).max(4.0) * 0.35);
                        gaps.push(GapHandle {
                            zone: make_zone(Rect::new(x0, y0, x1, y1)),
                            bar: make_bar(
                                Point::new(mid_x, mid_y - h_bar),
                                Point::new(mid_x, mid_y + h_bar),
                            ),
                            value: gap,
                        });
                    }
                    Direction::Column => {
                        let y0 = a.y1.min(b.y0);
                        let y1 = a.y1.max(b.y0);
                        let x0 = a.x0.min(b.x0);
                        let x1 = a.x1.max(b.x0);
                        let mid_x = (x0 + x1) / 2.0;
                        let mid_y = (y0 + y1) / 2.0;
                        let w_bar = half.min((x1 - x0).max(4.0) * 0.35);
                        gaps.push(GapHandle {
                            zone: make_zone(Rect::new(x0, y0, x1, y1)),
                            bar: make_bar(
                                Point::new(mid_x - w_bar, mid_y),
                                Point::new(mid_x + w_bar, mid_y),
                            ),
                            value: gap,
                        });
                    }
                }
            }
        }

        Some(LayoutHandles { padding, gaps })
    }

    /// Live pill position and formatted pixel value while dragging padding or gap.
    pub fn active_layout_pill(&self) -> Option<(Point, String)> {
        let gesture = self.gesture.as_ref()?;
        let handles = self.layout_handles()?;
        match gesture.action {
            Action::Padding { side, .. } => {
                let handle = handles.padding.into_iter().find(|p| p.side == side)?;
                let mid = handle.bar.p0.lerp(handle.bar.p1, 0.5);
                Some((mid, format_px(handle.value)))
            }
            Action::Gap { index, .. } => {
                let handle = handles
                    .gaps
                    .get(index)
                    .or_else(|| handles.gaps.first())
                    .copied()?;
                let mid = handle.bar.p0.lerp(handle.bar.p1, 0.5);
                Some((mid, format_px(handle.value)))
            }
            _ => None,
        }
    }

    /// Resize cursor direction if hovering or dragging an auto-layout padding/gap bar.
    pub(super) fn layout_handle_direction(&self, screen: Point) -> Option<Vec2> {
        let (_, item, layout) = self.layout_target()?;
        if let Some(gesture) = &self.gesture {
            return match gesture.action {
                Action::Padding { side, .. } => Some(turned(item.transform, side_axis(side))),
                Action::Gap { direction, .. } => Some(turned(item.transform, dir_axis(direction))),
                _ => None,
            };
        }
        let handles = self.layout_handles()?;
        let page = self.view.to_page(screen);
        let reach = BAR_REACH / self.view.zoom();
        if let Some(pad) = handles
            .padding
            .iter()
            .find(|p| point_to_segment(page, p.bar) <= reach)
        {
            return Some(turned(item.transform, side_axis(pad.side)));
        }
        if handles
            .gaps
            .iter()
            .any(|g| point_to_segment(page, g.bar) <= reach)
        {
            return Some(turned(item.transform, dir_axis(layout.direction)));
        }
        None
    }

    /// Whether `screen` hits an inset corner-radius dot or an auto-layout padding/gap handle.
    pub(super) fn has_direct_handle_at(&self, screen: Point) -> bool {
        self.corner_handle_at(screen).is_some() || self.layout_handle_at(screen).is_some()
    }

    pub(super) fn press_corner_radius(&self, screen: Point) -> Option<Action> {
        let corner = self.corner_handle_at(screen)?;
        let (node, _, initial) = self.corner_target()?;
        Some(Action::CornerRadius {
            node,
            corner,
            initial,
        })
    }

    pub(super) fn press_layout_handle(&self, screen: Point) -> Option<Action> {
        self.layout_handle_at(screen)
    }

    pub(super) fn drag_corner_radius(
        &self,
        gesture: &Gesture,
        node: NodeId,
        corner: usize,
        initial: [f64; 4],
    ) -> Option<Vec<Op>> {
        let item = gesture.before.item(node)?;
        let local = item.transform.inverse() * self.view.to_page(gesture.now);
        let (w, h) = (item.size.width, item.size.height);
        let max_r = (w.min(h) / 2.0).max(0.0);
        let (dx, dy) = match corner {
            0 => (local.x, local.y),
            1 => (w - local.x, local.y),
            2 => (w - local.x, h - local.y),
            _ => (local.x, h - local.y),
        };
        let mut radius = dx.min(dy).clamp(0.0, max_r);
        if self.snaps_to_pixels {
            radius = radius.round().min(max_r);
        }
        let mut radii = initial;
        if gesture.modifiers.alt {
            radii[corner] = radius;
        } else {
            radii = [radius; 4];
        }
        Some(vec![Op::Set {
            node,
            prop: Prop::CornerRadii(radii),
        }])
    }

    pub(super) fn drag_padding(
        &self,
        gesture: &Gesture,
        node: NodeId,
        side: usize,
        initial: [f64; 4],
    ) -> Option<Vec<Op>> {
        let item = gesture.before.item(node)?;
        let mut layout = self.document.node(node)?.auto_layout()?.clone();
        let start = item.transform.inverse() * self.view.to_page(gesture.start);
        let now = item.transform.inverse() * self.view.to_page(gesture.now);
        let d = now - start;
        let inward = match side {
            0 => d.y,
            1 => -d.x,
            2 => -d.y,
            _ => d.x,
        };
        let mut value = (initial[side] + inward).max(0.0);
        if self.snaps_to_pixels {
            value = value.round();
        }
        let mut padding = initial;
        if gesture.modifiers.shift {
            padding = [value; 4];
        } else if gesture.modifiers.alt {
            padding[side] = value;
            padding[(side + 2) % 4] = value;
        } else {
            padding[side] = value;
        }
        layout.padding = padding;
        Some(vec![Op::Set {
            node,
            prop: Prop::Layout(Some(layout)),
        }])
    }

    pub(super) fn drag_gap(
        &self,
        gesture: &Gesture,
        node: NodeId,
        initial: f64,
        direction: Direction,
    ) -> Option<Vec<Op>> {
        let item = gesture.before.item(node)?;
        let mut layout = self.document.node(node)?.auto_layout()?.clone();
        let start = item.transform.inverse() * self.view.to_page(gesture.start);
        let now = item.transform.inverse() * self.view.to_page(gesture.now);
        let d = now - start;
        let delta = match direction {
            Direction::Row => d.x,
            Direction::Column => d.y,
        };
        let mut gap = (initial + delta).max(0.0);
        if self.snaps_to_pixels {
            gap = gap.round();
        }
        layout.gap = Gap::Fixed(gap);
        Some(vec![Op::Set {
            node,
            prop: Prop::Layout(Some(layout)),
        }])
    }

    fn corner_handle_at(&self, screen: Point) -> Option<usize> {
        let page = self.view.to_page(screen);
        let reach = CORNER_REACH / self.view.zoom();
        self.corner_handles()
            .into_iter()
            .find(|handle| handle.position.distance(page) <= reach)
            .map(|handle| handle.index)
    }

    fn layout_handle_at(&self, screen: Point) -> Option<Action> {
        let (node, _, layout) = self.layout_target()?;
        let handles = self.layout_handles()?;
        let page = self.view.to_page(screen);
        let reach = BAR_REACH / self.view.zoom();
        if let Some(pad) = handles
            .padding
            .iter()
            .find(|p| point_to_segment(page, p.bar) <= reach)
        {
            return Some(Action::Padding {
                node,
                side: pad.side,
                initial: layout.padding,
            });
        }
        if let Some((index, _)) = handles
            .gaps
            .iter()
            .enumerate()
            .find(|(_, g)| point_to_segment(page, g.bar) <= reach)
            && let Gap::Fixed(initial) = layout.gap
        {
            return Some(Action::Gap {
                node,
                index,
                initial,
                direction: layout.direction,
            });
        }
        None
    }

    fn corner_target(&self) -> Option<(NodeId, &draftnook_scene::SceneItem, [f64; 4])> {
        let [id] = self.selection[..] else {
            return None;
        };
        if self.is_structure_fixed() {
            return None;
        }
        let node = self.document.node(id)?;
        if node.locked
            || !matches!(node.kind, NodeKind::Rectangle | NodeKind::Frame { .. })
            || self.document.instance(id).is_some()
        {
            return None;
        }
        let item = self.scene().item(id)?;
        Some((id, item, node.corner_radii))
    }

    fn layout_target(&self) -> Option<(NodeId, &draftnook_scene::SceneItem, &AutoLayout)> {
        let [id] = self.selection[..] else {
            return None;
        };
        if self.is_structure_fixed() {
            return None;
        }
        let node = self.document.node(id)?;
        if node.locked || self.document.instance(id).is_some() {
            return None;
        }
        let layout = node.auto_layout().filter(|layout| layout.grid.is_none())?;
        let item = self.scene().item(id)?;
        Some((id, item, layout))
    }
}

fn side_axis(side: usize) -> Vec2 {
    match side {
        0 | 2 => Vec2::new(0.0, 1.0),
        _ => Vec2::new(1.0, 0.0),
    }
}

fn dir_axis(direction: Direction) -> Vec2 {
    match direction {
        Direction::Row => Vec2::new(1.0, 0.0),
        Direction::Column => Vec2::new(0.0, 1.0),
    }
}

fn point_to_segment(p: Point, line: Line) -> f64 {
    let ab = line.p1 - line.p0;
    let len_sq = ab.hypot2();
    if len_sq < 1e-12 {
        return p.distance(line.p0);
    }
    let t = ((p - line.p0).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(line.p0 + ab * t)
}

fn format_px(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    rounded.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::tests::{ALT, NONE, SHIFT, drag, one_layer};
    use draftnook_doc::{Color, Document, Node, Parent};

    #[test]
    fn dragging_corner_dot_rounds_all_or_single_corner_with_alt() {
        let mut editor = one_layer(1.0);
        let id = editor.scene().items[0].node;
        editor.select(id);

        let handles = editor.corner_handles();
        assert_eq!(handles.len(), 4);
        let tl = handles[0].position;

        // Drag inward without Alt -> rounds all 4 corners uniformly.
        drag(&mut editor, (tl.x, tl.y), (24.0, 24.0), NONE);
        assert_eq!(editor.document.node(id).unwrap().corner_radii, [24.0; 4]);

        // Drag top-right corner inward with Alt -> rounds only corner 1.
        let tr = editor.corner_handles()[1].position;
        drag(&mut editor, (tr.x, tr.y), (90.0, 10.0), ALT);
        assert_eq!(
            editor.document.node(id).unwrap().corner_radii,
            [24.0, 10.0, 24.0, 24.0]
        );
    }

    #[test]
    fn dragging_auto_layout_padding_and_gap_handles_updates_layout() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Stack", Rect::new(0.0, 0.0, 200.0, 100.0));
        let mut layout = AutoLayout::new(Direction::Row);
        layout.padding = [12.0, 12.0, 12.0, 12.0];
        layout.gap = Gap::Fixed(10.0);
        frame.layout = Some(layout);
        let frame_id = document.add_node(frame).unwrap();
        for i in 0..2 {
            let child = Node::rectangle(
                Parent::Node(frame_id),
                format!("Item {i}"),
                Rect::new(0.0, 0.0, 40.0, 40.0),
                Color::hex(0),
            );
            document.add_node(child).unwrap();
        }
        let mut editor = Editor::new(document);
        editor.select(frame_id);

        let handles = editor.layout_handles().unwrap();
        assert_eq!(handles.padding.len(), 4);
        assert_eq!(handles.gaps.len(), 1);

        // Drag top padding bar downward by 8px with Alt -> top & bottom both become 20.
        let top_bar = handles.padding[0].bar;
        let mid = top_bar.p0.lerp(top_bar.p1, 0.5);
        drag(&mut editor, (mid.x, mid.y), (mid.x, mid.y + 8.0), ALT);
        assert_eq!(
            editor
                .document
                .node(frame_id)
                .unwrap()
                .auto_layout()
                .unwrap()
                .padding,
            [20.0, 12.0, 20.0, 12.0]
        );

        // Drag left padding bar inward by 4px with Shift -> all 4 sides become 16.
        let handles = editor.layout_handles().unwrap();
        let left_bar = handles.padding[3].bar;
        let mid = left_bar.p0.lerp(left_bar.p1, 0.5);
        drag(&mut editor, (mid.x, mid.y), (mid.x + 4.0, mid.y), SHIFT);
        assert_eq!(
            editor
                .document
                .node(frame_id)
                .unwrap()
                .auto_layout()
                .unwrap()
                .padding,
            [16.0, 16.0, 16.0, 16.0]
        );

        // Drag gap bar right by 6px -> gap increases from 10 to 16.
        let handles = editor.layout_handles().unwrap();
        let gap_bar = handles.gaps[0].bar;
        let mid = gap_bar.p0.lerp(gap_bar.p1, 0.5);
        drag(&mut editor, (mid.x, mid.y), (mid.x + 6.0, mid.y), NONE);
        assert_eq!(
            editor
                .document
                .node(frame_id)
                .unwrap()
                .auto_layout()
                .unwrap()
                .gap,
            Gap::Fixed(16.0)
        );
    }
}
