//! Dragging layers to another place inside of an auto layout.

use std::cmp::Ordering;

use draftnook_doc::kurbo::{Line, Point, Rect, Vec2};
use draftnook_doc::{AutoLayout, Direction, Op, Parent};

use super::{Action, Gesture, Moving};
use crate::Editor;

/// How far the line is from the first or last layer.
const LINE_DISTANCE: f64 = 4.0;

/// Where the dragged layers go if the drag ends now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Insertion {
    pub parent: Parent,
    /// In front of so many children.
    pub index: usize,
    /// Between the two neighbors, on the page.
    line: Line,
}

impl Editor {
    /// The line that shows where in an auto layout the dragged layers will be.
    pub fn insertion_line(&self) -> Option<Line> {
        let gesture = self.gesture.as_ref().filter(|gesture| gesture.moved)?;
        let Action::Move(moving) = &gesture.action else {
            return None;
        };
        Some(self.insertion(gesture, moving)?.line)
    }

    /// `None` if the pointer is not inside of an auto layout.
    pub(super) fn insertion(&self, gesture: &Gesture, moving: &Moving) -> Option<Insertion> {
        let parent = self.container(gesture, moving, gesture.now);
        let Parent::Node(id) = parent else {
            return None;
        };
        let node = self.document.node(id)?;
        let layout = node.auto_layout()?;
        let frame = gesture.before.item(id)?;
        let to_frame = frame.transform.inverse();
        // Hidden layers are not in the scene.
        let children = node.children.iter().enumerate().filter_map(|(index, id)| {
            let item = gesture.before.item(*id)?;
            let transform = to_frame * item.transform;
            Some((index, transform.transform_rect_bbox(item.size.to_rect())))
        });
        let children: Vec<_> = children.collect();
        let pointer = to_frame * self.view.to_page(gesture.now);
        let (index, line) = place(&children, layout, frame.size.to_rect(), pointer);
        Some(Insertion {
            parent,
            index,
            line: frame.transform * line,
        })
    }

    /// Over an auto layout, the others stay where they are until the end. Only layers from
    /// outside follow the pointer.
    pub(super) fn preview_insertion(&self) -> Option<Vec<Op>> {
        let gesture = self.gesture.as_ref()?;
        let Action::Move(moving) = &gesture.action else {
            return None;
        };
        self.insertion(gesture, moving)?;
        let distance = self.distance(gesture);
        Some(if gesture.modifiers.alt {
            let page = Parent::Page(self.page);
            let front = self.document.children(page).map_or(0, <[_]>::len);
            self.insert_copies(&moving.copies, Some((page, front)), distance)
        } else {
            self.move_layers_by(&moving.layers, distance)
        })
    }

    /// Whether a movement leads to the next or the previous layers of an auto layout.
    /// `None` if the first selected layer is not in one.
    pub(super) fn along_layout(&self, distance: Vec2) -> Option<Ordering> {
        let node = self.document.node(*self.selection.first()?)?;
        let direction = self.document.layout_around(node)?.direction;
        main(direction, distance.to_point()).partial_cmp(&0.0)
    }
}

fn main(direction: Direction, point: Point) -> f64 {
    match direction {
        Direction::Row => point.x,
        Direction::Column => point.y,
    }
}

/// The index and the line for this place in a frame. Every child comes with its index.
fn place(
    children: &[(usize, Rect)],
    layout: &AutoLayout,
    frame: Rect,
    pointer: Point,
) -> (usize, Line) {
    let main = |point| main(layout.direction, point);
    let is_after = |(_, child): &&(usize, Rect)| main(child.center()) > main(pointer);
    let next = children.iter().find(is_after);
    let previous = children.iter().rev().find(|child| !is_after(child));
    let start = |child: &(usize, Rect)| main(child.1.origin());
    let end = |child: &(usize, Rect)| main(Point::new(child.1.x1, child.1.y1));
    let [top, right, bottom, left] = layout.padding;
    let inner = Rect::new(left, top, frame.x1 - right, frame.y1 - bottom);
    let (index, at) = match (previous, next) {
        (Some(previous), Some(next)) => (next.0, (end(previous) + start(next)) / 2.0),
        (None, Some(next)) => (next.0, start(next) - LINE_DISTANCE),
        (Some(previous), None) => (previous.0 + 1, end(previous) + LINE_DISTANCE),
        (None, None) => (0, main(inner.origin())),
    };
    let area = children.iter().map(|(_, child)| *child);
    let area = area.reduce(|all, child| all.union(child)).unwrap_or(inner);
    let line = match layout.direction {
        Direction::Row => Line::new((at, area.y0), (at, area.y1)),
        Direction::Column => Line::new((area.x0, at), (area.x1, at)),
    };
    (index, line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::kurbo::Size;
    use draftnook_doc::{Color, Document, Gap, Node, NodeId};

    fn layout(direction: Direction) -> AutoLayout {
        AutoLayout {
            gap: Gap::Fixed(10.0),
            padding: [5.0; 4],
            ..AutoLayout::new(direction)
        }
    }

    #[test]
    fn the_pointer_decides_between_which_layers() {
        let frame = Rect::new(0.0, 0.0, 200.0, 100.0);
        // The second child is hidden.
        let children = [
            (0, Rect::new(5.0, 5.0, 25.0, 45.0)),
            (2, Rect::new(35.0, 5.0, 55.0, 25.0)),
        ];
        let row = layout(Direction::Row);
        for (x, index, line) in [
            (0.0, 0, 1.0),
            (14.0, 0, 1.0),
            (16.0, 2, 30.0),
            (99.0, 3, 59.0),
        ] {
            let expected = (index, Line::new((line, 5.0), (line, 45.0)));
            assert_eq!(place(&children, &row, frame, Point::new(x, 90.0)), expected);
        }
        let column = layout(Direction::Column);
        let line = Line::new((5.0, 5.0), (195.0, 5.0));
        assert_eq!(place(&[], &column, frame, Point::ZERO), (0, line));
    }

    /// A row at (100, 100) with the layers a, b and c, each 20 x 20.
    fn row() -> (Editor, NodeId, [NodeId; 3]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Row", Rect::new(100.0, 100.0, 200.0, 130.0));
        frame.layout = Some(layout(Direction::Row));
        let frame = document.add_node(frame).unwrap();
        let ids = ["a", "b", "c"].map(|name| {
            let rect = Size::new(20.0, 20.0).to_rect();
            // Frames, to see that they are not entered.
            let node = Node::frame(Parent::Node(frame), name, rect);
            document.add_node(node).unwrap()
        });
        (Editor::new(document), frame, ids)
    }

    fn drag(editor: &mut Editor, id: NodeId, from: (f64, f64), to: (f64, f64)) {
        // The layers are so small that the pointer would hit a handle.
        editor.pick_up(id, from.into(), Modifiers::NONE);
        editor.pointer_move(to.into(), Modifiers::NONE);
    }

    #[test]
    fn dragging_changes_the_order_at_the_end() {
        let (mut editor, frame, [a, b, c]) = row();
        let order = |editor: &Editor| editor.document.node(frame).unwrap().children.clone();
        drag(&mut editor, a, (110.0, 115.0), (155.0, 115.0));
        let line = editor.insertion_line().unwrap();
        assert_eq!(line, Line::new((160.0, 105.0), (160.0, 125.0)));
        assert!(editor.drop_target().is_none());
        let place = |editor: &Editor, id| editor.scene().item(id).unwrap().bounds().x0;
        assert_eq!(place(&editor, a), 105.0);
        editor.pointer_up();
        assert_eq!(order(&editor), [b, a, c]);
        assert_eq!(place(&editor, a), 135.0);
        editor.run(Command::Undo);
        assert_eq!(order(&editor), [a, b, c]);

        editor.nudge(Vec2::new(1.0, 0.0));
        assert_eq!(order(&editor), [b, a, c]);
        editor.nudge(Vec2::new(0.0, 1.0));
        editor.nudge(Vec2::new(-10.0, 0.0));
        assert_eq!(order(&editor), [a, b, c]);
    }

    #[test]
    fn layers_can_enter_and_leave_an_auto_layout() {
        let (mut editor, frame, [a, b, c]) = row();
        let rect = Rect::new(0.0, 0.0, 20.0, 20.0);
        let page = Parent::Page(editor.page());
        let node = Node::rectangle(page, "New", rect, Color::hex(0));
        let new = editor.source.add_node(node).unwrap();
        editor.refresh();
        drag(&mut editor, new, (10.0, 10.0), (132.0, 115.0));
        assert_eq!(editor.drop_target().unwrap().node, frame);
        // It follows the pointer.
        let bounds = |editor: &Editor, id| editor.scene().item(id).unwrap().bounds();
        assert_eq!(bounds(&editor, new).origin(), Point::new(122.0, 105.0));
        editor.pointer_up();
        assert_eq!(
            editor.document.node(frame).unwrap().children,
            [a, new, b, c]
        );
        assert_eq!(bounds(&editor, new).origin(), Point::new(135.0, 105.0));

        drag(&mut editor, c, (200.0, 115.0), (200.0, 315.0));
        assert!(editor.insertion_line().is_none());
        editor.pointer_up();
        assert_eq!(editor.document.node(c).unwrap().parent, page);
        assert_eq!(bounds(&editor, c).origin(), Point::new(195.0, 305.0));
    }
}
