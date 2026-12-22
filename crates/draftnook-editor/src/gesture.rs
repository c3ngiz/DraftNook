//! What happens between pressing and releasing the mouse button.

use draftnook_doc::kurbo::{Point, Rect, Size, Vec2};
use draftnook_doc::{Color, Node, NodeId, Op, Parent, Subtree};

use crate::Editor;

/// A shorter movement still counts as a click, in screen pixels.
const DRAG_DISTANCE: f64 = 3.0;
/// A click with a drawing tool creates a layer of this size.
const CLICK_SIZE: Size = Size::new(100.0, 100.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Move,
    Rectangle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
}

/// The state between pressing and releasing. The real document stays as it is until the
/// end, and the canvas shows a changed copy.
#[derive(Debug, Clone)]
pub(crate) struct Gesture {
    action: Action,
    /// Screen coordinates, like `now`.
    start: Point,
    now: Point,
    modifiers: Modifiers,
    /// Whether the pointer has moved far enough to be more than a click.
    moved: bool,
}

#[derive(Debug, Clone)]
enum Action {
    Draw { id: NodeId },
}

impl Editor {
    /// All points count from the top left corner of the canvas.
    pub fn pointer_down(&mut self, now: Point, modifiers: Modifiers) {
        let action = match self.tool {
            Tool::Move => {
                let hit = self.scene().hit_test(self.view.to_page(now));
                self.selection = Vec::from_iter(hit);
                return;
            }
            Tool::Rectangle => Action::Draw {
                id: self.document.reserve_id(),
            },
        };
        self.gesture = Some(Gesture {
            action,
            start: now,
            now,
            modifiers,
            moved: false,
        });
    }

    /// Also call this when only the modifiers change, because they take effect at once.
    pub fn pointer_move(&mut self, now: Point, modifiers: Modifiers) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        if (gesture.now, gesture.modifiers) == (now, modifiers) {
            return;
        }
        gesture.now = now;
        gesture.modifiers = modifiers;
        gesture.moved |= now.distance(gesture.start) >= DRAG_DISTANCE;
        if gesture.moved {
            let ops = self.gesture_ops();
            self.preview(ops);
        }
    }

    /// Turns the gesture into one undo step.
    pub fn pointer_up(&mut self) {
        let ops = self.gesture_ops();
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        self.commit(ops);
        match gesture.action {
            Action::Draw { id } => {
                self.selection = vec![id];
                self.tool = Tool::Move;
            }
        }
    }

    /// Stops a gesture without a change. Without a gesture, it goes back one level: from
    /// a tool to Move, and then from a selection to none.
    pub fn cancel(&mut self) {
        if self.gesture.take().is_some() {
            self.refresh();
        } else if self.tool != Tool::Move {
            self.tool = Tool::Move;
        } else {
            self.selection.clear();
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.gesture.is_some()
    }

    /// The change that the gesture would make if it ended now.
    fn gesture_ops(&self) -> Vec<Op> {
        let Some(gesture) = &self.gesture else {
            return vec![];
        };
        match gesture.action {
            Action::Draw { id } => self.draw(gesture, id),
        }
    }

    /// Whole numbers, because edges between two pixels look blurred.
    fn page_point(&self, screen: Point) -> Point {
        self.view.to_page(screen).round()
    }

    fn draw(&self, gesture: &Gesture, id: NodeId) -> Vec<Op> {
        let start = self.page_point(gesture.start);
        let rect = if gesture.moved {
            let distance = self.page_point(gesture.now) - start;
            drawn_rect(start, distance, gesture.modifiers)
        } else {
            Rect::from_origin_size(start, CLICK_SIZE)
        };
        let parent = Parent::Page(self.page);
        let node = Node::rectangle(parent, "Rectangle", rect, Color::hex(0xBDB8AE));
        vec![Op::Insert {
            subtree: Subtree::single(id, node),
            parent,
            index: self.document.children(parent).map_or(0, <[_]>::len),
        }]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::Document;

    const NONE: Modifiers = Modifiers {
        shift: false,
        alt: false,
    };
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ..NONE
    };
    const ALT: Modifiers = Modifiers { alt: true, ..NONE };

    fn drag(editor: &mut Editor, from: (f64, f64), to: (f64, f64), modifiers: Modifiers) {
        editor.pointer_down(from.into(), modifiers);
        editor.pointer_move(to.into(), modifiers);
        editor.pointer_up();
    }

    fn bounds(editor: &Editor) -> Vec<Rect> {
        let items = editor.scene().items.iter();
        items.map(|item| item.bounds()).collect()
    }

    /// An empty page at 100%, where screen and page coordinates are equal.
    fn empty() -> Editor {
        Editor::new(Document::new())
    }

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
    fn cancel_goes_back_one_level_at_a_time() {
        let mut editor = empty();
        editor.tool = Tool::Rectangle;
        editor.pointer_down((10.0, 10.0).into(), NONE);
        editor.pointer_move((50.0, 50.0).into(), NONE);
        assert_eq!(bounds(&editor).len(), 1, "the preview is visible");
        editor.cancel();
        editor.pointer_up();
        assert!(bounds(&editor).is_empty());
        assert!(!editor.is_enabled(Command::Undo));
        assert_eq!(editor.tool, Tool::Rectangle);
        editor.cancel();
        assert_eq!(editor.tool, Tool::Move);
    }
}
