//! New layers: how large they get while they are drawn, and where they belong.

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{
    Color, DocumentKind, LineEnd, Node, NodeId, NodeKind, Op, Parent, Subtree, TextContent,
    TextSizing,
};

use super::{Gesture, INK};
use crate::board::{board_layer, click_size};
use crate::layout::resize::line_between;
use crate::{Editor, Modifiers, NEW_FILL, NEW_STROKE, Tool};

/// A click with a drawing tool creates a layer of this size.
const CLICK_SIZE: Size = Size::new(100.0, 100.0);

const SECTION_FILL: Color = Color::hex(0xF1EFEA);

fn new_layer(tool: Tool, parent: Parent, rect: Rect) -> Node {
    match tool {
        Tool::Frame => Node::frame(parent, "Frame", rect),
        Tool::Section => Node::shape(parent, "Section", rect, SECTION_FILL, NodeKind::Section),
        Tool::Ellipse => Node::shape(parent, "Ellipse", rect, NEW_FILL, NodeKind::FULL_ELLIPSE),
        Tool::Polygon => {
            let kind = NodeKind::Polygon { points: 3 };
            Node::shape(parent, "Polygon", rect, NEW_FILL, kind)
        }
        Tool::Star => {
            let kind = NodeKind::Star {
                points: 5,
                inner_ratio: 0.4,
            };
            Node::shape(parent, "Star", rect, NEW_FILL, kind)
        }
        Tool::Text => {
            let content = TextContent {
                sizing: match rect.width() {
                    0.0 => TextSizing::AutoWidth,
                    _ => TextSizing::AutoHeight,
                },
                ..TextContent::new("")
            };
            new_text(parent, rect, content)
        }
        Tool::Line => new_line(parent, "Line", LineEnd::Plain),
        Tool::Arrow => new_line(parent, "Arrow", LineEnd::Arrow),
        _ => Node::rectangle(parent, "Rectangle", rect, NEW_FILL),
    }
}

pub(crate) fn new_text(parent: Parent, rect: Rect, content: TextContent) -> Node {
    Node::shape(parent, "Text", rect, INK, NodeKind::Text(content))
}

fn new_line(parent: Parent, name: &str, end: LineEnd) -> Node {
    let start = LineEnd::Plain;
    Node {
        strokes: vec![NEW_STROKE],
        ..Node::new(parent, name, Rect::ZERO, NodeKind::Line { start, end })
    }
}

/// Shift draws a square, and Alt draws from the center.
fn drawn_rect(start: Point, mut distance: Vec2, modifiers: Modifiers) -> Rect {
    if modifiers.shift {
        let side = distance.x.abs().max(distance.y.abs());
        distance = Vec2::new(side.copysign(distance.x), side.copysign(distance.y));
    }
    let opposite = if modifiers.alt {
        start - distance
    } else {
        start
    };
    // This also sorts the corners, so drawing works in all directions.
    Rect::from_points(opposite, start + distance)
}

impl Editor {
    pub(super) fn draw(&self, gesture: &Gesture, tool: Tool, id: NodeId) -> Vec<Op> {
        if tool == Tool::Stamp {
            return self.draw_stamp(gesture, id);
        }
        let start = match gesture.moved {
            true => self.snap_point(gesture, gesture.start).0,
            false => self.page_point(gesture.start),
        };
        let end = self.draw_snap(gesture).0;
        let is_board = self.document.kind() == DocumentKind::Board;
        let rect = if gesture.moved {
            let distance = end - start;
            drawn_rect(start, distance, gesture.modifiers)
        } else if tool == Tool::Text {
            // The first line is centered on the pointer.
            let half = 0.6 * self.new_text_size();
            Rect::from_origin_size(start - Vec2::new(0.0, half.round()), Size::ZERO)
        } else if let Some(size) = click_size(tool).filter(|_| is_board) {
            Rect::from_center_size(start, size)
        } else {
            Rect::from_origin_size(start, CLICK_SIZE)
        };
        let is_section = tool == Tool::Section;
        let parent = self.container_at(&gesture.before, start, &[], is_section);
        let node = is_board.then(|| board_layer(tool, parent, rect)).flatten();
        let mut node = node.unwrap_or_else(|| new_layer(tool, parent, rect));
        if let NodeKind::Text(content) = &mut node.kind {
            content.size = self.new_text_size();
        }
        if let NodeKind::Line { .. } = node.kind {
            let end = if gesture.moved {
                end
            } else {
                start + Vec2::new(CLICK_SIZE.width, 0.0)
            };
            (node.transform, node.size) = line_between(start, end, gesture.modifiers);
        }
        if is_section {
            return self.draw_section(id, node, rect);
        }
        Vec::from_iter(self.insert(id, node))
    }

    /// The new section goes behind everything and takes in what it surrounds.
    fn draw_section(&self, id: NodeId, section: Node, area: Rect) -> Vec<Op> {
        let parent = section.parent;
        let into_section = Affine::translate(-area.origin().to_vec2());
        let mut ops = vec![self.insert_at(Subtree::single(id, section), parent, 0)];
        let siblings = self.document.children(parent).unwrap_or_default();
        let inside = siblings.iter().filter(|sibling| {
            let item = self.scene().item(**sibling);
            item.is_some_and(|item| !item.locked && area.union(item.bounds()) == area)
        });
        for (index, node) in inside.enumerate() {
            ops.push(Op::Move {
                node: *node,
                parent: Parent::Node(id),
                index,
            });
            ops.extend(self.moved_to(*node, into_section));
        }
        ops
    }

    /// Inserts a layer in front of the others in its parent. Its transform is given for
    /// the page.
    pub(super) fn insert(&self, id: NodeId, node: Node) -> Option<Op> {
        let parent = node.parent;
        let index = self.document.children(parent)?.len();
        Some(self.insert_at(Subtree::single(id, node), parent, index))
    }

    /// Creates a frame of this size in the middle of the canvas.
    pub fn add_frame(&mut self, name: &str, size: Size) {
        let center = self.page_point(self.canvas_size().to_rect().center());
        let rect = Rect::from_center_size(center, size);
        let rect = rect.with_origin(rect.origin().round());
        let id = self.source.reserve_id();
        let node = Node::frame(Parent::Page(self.page), name, rect);
        self.commit(Vec::from_iter(self.insert(id, node)));
        self.selection = vec![id];
        self.tool = Tool::Move;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::tests::{ALT, NONE, SHIFT, bounds, drag, empty, one_layer};
    use crate::{Command, Modifiers, Tool};
    use draftnook_doc::{Prop, Transform};

    #[test]
    fn draws_in_every_direction() {
        for (from, to) in [
            ((10.0, 20.0), (40.0, 60.0)),
            ((40.0, 20.0), (10.0, 60.0)),
            ((10.0, 60.0), (40.0, 20.0)),
            ((40.0, 60.0), (10.0, 20.0)),
        ] {
            let mut editor = empty();
            editor.tool = Tool::Rectangle;
            drag(&mut editor, from, to, NONE);
            assert_eq!(bounds(&editor), [Rect::new(10.0, 20.0, 40.0, 60.0)]);
            assert_eq!(editor.tool, Tool::Move);
            assert_eq!(editor.selection.len(), 1);
            editor.run(Command::Undo);
            assert!(!editor.is_enabled(Command::Undo), "one gesture is one step");
            assert!(bounds(&editor).is_empty());
        }
    }

    #[test]
    fn shift_draws_a_square_and_alt_from_the_center() {
        let start = Point::new(100.0, 100.0);
        let distance = Vec2::new(-30.0, 20.0);
        let both = Modifiers {
            shift: true,
            alt: true,
            ..NONE
        };
        for (modifiers, expected) in [
            (SHIFT, Rect::new(70.0, 100.0, 100.0, 130.0)),
            (ALT, Rect::new(70.0, 80.0, 130.0, 120.0)),
            (both, Rect::new(70.0, 70.0, 130.0, 130.0)),
        ] {
            assert_eq!(drawn_rect(start, distance, modifiers), expected);
        }
    }

    #[test]
    fn a_click_creates_a_layer_of_default_size() {
        let mut editor = empty();
        editor.tool = Tool::Rectangle;
        drag(&mut editor, (10.2, 20.4), (11.0, 21.0), NONE);
        assert_eq!(bounds(&editor), [Rect::new(10.0, 20.0, 110.0, 120.0)]);
    }

    #[test]
    fn new_layers_belong_to_the_frame_where_they_start() {
        let mut editor = empty();
        editor.add_frame("Frame", Size::new(200.0, 100.0));
        let frame = editor.selection[0];
        // The frame reaches from (-100, -50) to (100, 50), because the canvas has no size.
        for (from, to, expected) in [
            ((0.0, 0.0), (20.0, 20.0), Parent::Node(frame)),
            ((90.0, 0.0), (300.0, 20.0), Parent::Node(frame)),
            ((110.0, 0.0), (50.0, 20.0), Parent::Page(editor.page)),
        ] {
            editor.tool = Tool::Rectangle;
            drag(&mut editor, from, to, NONE);
            let id = editor.selection[0];
            assert_eq!(editor.document.node(id).unwrap().parent, expected);
            let bounds = editor.scene().item(id).unwrap().bounds();
            assert_eq!(bounds, Rect::from_points(from, to));
        }
    }

    #[test]
    fn a_new_section_takes_in_what_it_surrounds() {
        let mut editor = one_layer(1.0);
        let layer = editor.scene().items[0].node;
        let old = bounds(&editor)[0];
        let before = editor.document.clone();
        editor.run(Command::SectionTool);
        drag(&mut editor, (-20.0, -30.0), (300.0, 300.0), NONE);
        let section = editor.selection[0];
        let parent = |editor: &Editor, id| editor.document.node(id).unwrap().parent;
        assert_eq!(parent(&editor, layer), Parent::Node(section));
        assert_eq!(editor.scene().item(layer).unwrap().bounds(), old);

        // Its content moves with it, and it never goes into a frame.
        editor.commit(vec![Op::Set {
            node: section,
            prop: Prop::Transform(Transform::at((100.0, 100.0).into())),
        }]);
        let moved = editor.scene().item(layer).unwrap().bounds();
        assert_eq!(moved, old + Vec2::new(120.0, 130.0));
        let page = Parent::Page(editor.page);
        let frame = Node::frame(page, "Frame", Rect::new(500.0, 0.0, 900.0, 400.0));
        let frame = editor.source.add_node(frame).unwrap();
        editor.refresh();
        editor.run(Command::SectionTool);
        drag(&mut editor, (600.0, 50.0), (700.0, 100.0), NONE);
        assert_eq!(parent(&editor, editor.selection[0]), page);
        assert_eq!(parent(&editor, frame), page);
        editor.run(Command::Undo);
        editor.source.apply(Op::Remove { node: frame }).unwrap();
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert_eq!(editor.document.node(layer), before.node(layer));
    }
}
