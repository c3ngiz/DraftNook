//! Turning layers by dragging just outside of a corner.

use draftnook_doc::Op;
use draftnook_doc::kurbo::{Affine, Point, Vec2};

use super::{Action, Gesture, HANDLE_REACH, SelectionBox, Tool};
use crate::Editor;
use crate::group::place;

/// How far from a corner a drag can start, in screen pixels.
const REACH: f64 = 20.0;
/// With Shift, in degrees.
const STEP: f64 = 15.0;

impl Editor {
    /// Whether the pointer is rotating the selection, or a drag from here would.
    pub fn rotates_at(&self, screen: Point) -> bool {
        match &self.gesture {
            Some(gesture) => matches!(gesture.action, Action::Rotate),
            None => self.can_rotate_at(screen),
        }
    }

    pub(super) fn can_rotate_at(&self, screen: Point) -> bool {
        if self.tool != Tool::Move
            || self.is_typing()
            || self.cropping.is_some()
            || self.is_structure_fixed()
        {
            return false;
        }
        let area = self.selection_box();
        let Some(area) = area.filter(|area| !area.is_locked && !area.is_line) else {
            return false;
        };
        let zoom = self.view.zoom();
        let point = area.transform.inverse() * self.view.to_page(screen);
        let rect = area.size.to_rect();
        let corner = Point::new(
            point.x.clamp(rect.x0, rect.x1),
            point.y.clamp(rect.y0, rect.y1),
        );
        let is_corner =
            [rect.x0, rect.x1].contains(&corner.x) && [rect.y0, rect.y1].contains(&corner.y);
        let distance = point.distance(corner) * zoom;
        is_corner && distance > HANDLE_REACH && distance <= REACH
    }

    /// The angle to show during the gesture: that of a single layer, or how far several
    /// ones were turned.
    pub fn shown_angle(&self) -> Option<f64> {
        let gesture = self.gesture.as_ref().filter(|gesture| gesture.moved)?;
        if !matches!(gesture.action, Action::Rotate) {
            return None;
        }
        match self.selection[..] {
            [id] => Some(self.shown().node(id)?.transform.rotation),
            _ => Some(self.turn(gesture)?.1),
        }
    }

    /// Around which point of the page the layers turn, and how far.
    fn turn(&self, gesture: &Gesture) -> Option<(Point, f64)> {
        let area = self.box_in(&gesture.before)?;
        let center = area.transform * area.size.to_rect().center();
        let from = self.view.to_page(gesture.start) - center;
        let to = self.view.to_page(gesture.now) - center;
        let step = if gesture.modifiers.shift { STEP } else { 1.0 };
        Some((center, angle_between(from, to, box_angle(&area), step)))
    }

    pub(super) fn rotate(&self, gesture: &Gesture) -> Option<Vec<Op>> {
        let (center, degrees) = self.turn(gesture)?;
        let turn = Affine::rotate_about(degrees.to_radians(), center);
        let ops = self.top_selection().into_iter().filter_map(|id| {
            let node = self.document.measured(id)?;
            let parent = self.document.to_page(node.parent);
            let old = parent * node.transform.to_affine(node.size);
            let new = parent.inverse() * turn * old;
            let transform = node.transform.with_affine(new, node.size);
            Some(place(&self.document, id, transform, node.size))
        });
        Some(ops.flatten().collect())
    }
}

/// How far the box is turned on the page, in degrees.
fn box_angle(area: &SelectionBox) -> f64 {
    let [a, b, ..] = area.transform.as_coeffs();
    b.atan2(a).to_degrees()
}

/// The turn from one direction to another, in degrees. Together with the angle before, it
/// is a multiple of `step`.
fn angle_between(from: Vec2, to: Vec2, before: f64, step: f64) -> f64 {
    let turned = (to.atan2() - from.atan2()).to_degrees();
    let after = ((before + turned) / step).round() * step;
    180.0 - (180.0 - (after - before)).rem_euclid(360.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{AutoLayout, Color, Direction, Document, Node, NodeKind, Parent, Sizing};

    #[test]
    fn the_angle_follows_the_pointer_across_half_a_turn() {
        let at = |degrees: f64| Vec2::from_angle(degrees.to_radians()) * 50.0;
        for (from, to, before, step, expected) in [
            (0.0, 90.0, 0.0, 1.0, 90.0),
            (170.0, -170.0, 0.0, 1.0, 20.0),
            (-170.0, 170.0, 0.0, 1.0, -20.0),
            (0.0, 52.0, 0.0, 15.0, 45.0),
            (0.0, 10.0, 7.0, 15.0, 8.0),
            (45.0, 45.4, 0.0, 1.0, 0.0),
        ] {
            let actual = angle_between(at(from), at(to), before, step);
            assert!((actual - expected).abs() < 1e-9, "{actual} for {expected}");
        }
    }

    #[test]
    fn turning_a_group_and_back_changes_nothing() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 200.0, 100.0);
        let mut frame = Node::frame(page, "Frame", rect);
        frame.layout = Some(AutoLayout::new(Direction::Row));
        let frame = document.add_node(frame).unwrap();
        let group = Node::new(Parent::Node(frame), "Group", Rect::ZERO, NodeKind::Group);
        let group = document.add_node(group).unwrap();
        for (x, parent) in [(0.0, group), (50.0, group), (0.0, frame)] {
            let rect = Rect::new(x, 0.0, x + 40.0, 40.0);
            let mut node = Node::rectangle(Parent::Node(parent), "Item", rect, Color::hex(0));
            if parent == frame {
                node.sizing[0] = Sizing::Fill;
            }
            document.add_node(node).unwrap();
        }
        let mut editor = Editor::new(document);
        let before = editor.document.clone();
        editor.selection = vec![group];
        let turn = |editor: &mut Editor, from: (f64, f64), to: (f64, f64)| {
            let center = editor
                .scene()
                .item(editor.selection[0])
                .unwrap()
                .bounds()
                .center();
            let at = |(x, y): (f64, f64)| center + Vec2::new(x, y);
            editor.pointer_down(at(from), Modifiers::NONE);
            editor.pointer_move(at(to), Modifiers::NONE);
            editor.pointer_up();
        };
        turn(&mut editor, (55.0, 30.0), (-30.0, 55.0));
        let size = editor.scene().item(group).unwrap().bounds().size();
        assert!((size.width - 40.0).abs() < 1e-3, "{size:?}");
        turn(&mut editor, (-30.0, 55.0), (55.0, 30.0));
        assert_eq!(editor.document, before);

        // A layer that fills the frame keeps the size that it has.
        let item = *editor
            .document
            .node(frame)
            .unwrap()
            .children
            .last()
            .unwrap();
        let size = editor.document.node(item).unwrap().size;
        editor.selection = vec![item];
        let half = size / 2.0;
        turn(
            &mut editor,
            (half.width + 8.0, half.height + 8.0),
            (-60.0, 60.0),
        );
        let node = editor.document.node(item).unwrap();
        assert_eq!((node.size, node.sizing), (size, [Sizing::Fixed; 2]));
        assert!(!node.transform.is_upright());
    }

    #[test]
    fn dragging_outside_of_a_corner_turns_around_the_common_center() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut add = |x: f64| {
            let rect = Rect::new(x, 0.0, x + 100.0, 100.0);
            let node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
            document.add_node(node).unwrap()
        };
        let (a, b) = (add(0.0), add(200.0));
        let before = document.clone();
        let mut editor = Editor::new(document);
        let near = |editor: &Editor, id, expected: (f64, f64)| {
            let center = editor.scene().item(id).unwrap().bounds().center();
            assert!(center.distance(expected.into()) < 1e-6, "{center:?}");
        };

        editor.selection = vec![a];
        assert!(!editor.rotates_at((50.0, 110.0).into()));
        assert!(!editor.rotates_at((102.0, 102.0).into()), "that resizes");
        // Around (50, 50), by a quarter turn.
        editor.pointer_down((110.0, 110.0).into(), Modifiers::NONE);
        editor.pointer_move((-10.0, 110.0).into(), Modifiers::NONE);
        assert_eq!(editor.shown_angle(), Some(90.0));
        editor.pointer_up();
        near(&editor, a, (50.0, 50.0));

        editor.selection = vec![a, b];
        editor.pointer_down((310.0, 110.0).into(), Modifiers::NONE);
        editor.pointer_move((90.0, 210.0).into(), Modifiers::NONE);
        editor.pointer_up();
        near(&editor, a, (150.0, -50.0));
        near(&editor, b, (150.0, 150.0));
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert_eq!(editor.document, before);
    }
}
