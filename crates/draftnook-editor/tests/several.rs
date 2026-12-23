//! Selecting, moving and resizing several layers with the mouse.

#![allow(clippy::unwrap_used)]

use draftnook_doc::kurbo::{Point, Rect, Size};
use draftnook_doc::{Color, Document, Node, NodeId, Parent};
use draftnook_editor::{Command, Editor, Modifiers};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};

struct Test {
    editor: Editor,
    a: NodeId,
    b: NodeId,
}

/// A rectangle on the page from (0, 0) to (100, 100), and one inside a frame, which is on
/// the page from (200, 100) to (300, 200).
fn test() -> Test {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let add = |document: &mut Document, parent, rect| {
        let node = Node::rectangle(parent, "Rectangle", rect, Color::hex(0));
        document.add_node(node).unwrap()
    };
    let a = add(&mut document, page, Rect::new(0.0, 0.0, 100.0, 100.0));
    let frame = Node::frame(page, "Frame", Rect::new(180.0, 80.0, 500.0, 400.0));
    let frame = Parent::Node(document.add_node(frame).unwrap());
    let b = add(&mut document, frame, Rect::new(20.0, 20.0, 120.0, 120.0));
    let mut editor = Editor::new(document);
    editor.set_canvas_size(Size::new(1000.0, 800.0));
    Test { editor, a, b }
}

impl Test {
    /// Points are on the page. Ctrl keeps layers from snapping to each other.
    fn drag(&mut self, from: (f64, f64), to: (f64, f64), modifiers: Modifiers) {
        let screen = |point: (f64, f64)| self.editor.view.to_screen(Point::from(point));
        let (from, to) = (screen(from), screen(to));
        self.editor.pointer_down(from, modifiers);
        self.editor.pointer_move(to, modifiers);
        self.editor.pointer_up();
    }

    fn click(&mut self, at: (f64, f64), modifiers: Modifiers) {
        self.drag(at, at, modifiers);
    }

    fn bounds(&self, node: NodeId) -> Rect {
        let bounds = self.editor.scene().item(node).unwrap().bounds();
        let round = |value: f64| (value * 1e6).round() / 1e6;
        Rect::new(
            round(bounds.x0),
            round(bounds.y0),
            round(bounds.x1),
            round(bounds.y1),
        )
    }
}

#[test]
fn shift_adds_and_removes() {
    let mut test = test();
    let (a, b) = (test.a, test.b);
    test.click((50.0, 50.0), Modifiers::NONE);
    test.click((250.0, 150.0), SHIFT);
    assert_eq!(test.editor.selection(), [a, b]);
    test.click((50.0, 50.0), SHIFT);
    assert_eq!(test.editor.selection(), [b]);
    // Missing everything with Shift keeps the selection.
    test.click((150.0, 50.0), SHIFT);
    assert_eq!(test.editor.selection(), [b]);
}

#[test]
fn dragging_one_moves_all_and_clicking_one_selects_it() {
    let mut test = test();
    test.click((50.0, 50.0), Modifiers::NONE);
    test.click((250.0, 150.0), SHIFT);
    test.drag((50.0, 50.0), (60.0, 55.0), Modifiers::NONE);
    assert_eq!(test.bounds(test.a), Rect::new(10.0, 5.0, 110.0, 105.0));
    assert_eq!(test.bounds(test.b), Rect::new(210.0, 105.0, 310.0, 205.0));
    test.editor.run(Command::Undo);
    assert_eq!(test.bounds(test.b), Rect::new(200.0, 100.0, 300.0, 200.0));
    test.click((50.0, 50.0), Modifiers::NONE);
    assert_eq!(test.editor.selection(), [test.a]);
}

#[test]
fn resizing_stretches_the_box_around_layers_of_different_frames() {
    let mut test = test();
    test.click((50.0, 50.0), Modifiers::NONE);
    test.click((250.0, 150.0), SHIFT);
    // The box reaches from (0, 0) to (300, 200) and becomes half as wide.
    test.drag((300.0, 100.0), (150.0, 100.0), Modifiers::NONE);
    assert_eq!(test.bounds(test.a), Rect::new(0.0, 0.0, 50.0, 100.0));
    assert_eq!(test.bounds(test.b), Rect::new(100.0, 100.0, 150.0, 200.0));
    // Past the other side, everything is mirrored.
    test.drag((150.0, 100.0), (-150.0, 100.0), Modifiers::NONE);
    assert_eq!(test.bounds(test.a), Rect::new(-50.0, 0.0, 0.0, 100.0));
    assert_eq!(test.bounds(test.b), Rect::new(-150.0, 100.0, -100.0, 200.0));
}

#[test]
fn a_layer_and_its_parent_are_never_selected_together() {
    let mut test = test();
    let frame = test.editor.document().pages()[0].children[1];
    test.editor.toggle(test.a);
    test.editor.toggle(test.b);
    test.editor.toggle(frame);
    assert_eq!(test.editor.selection(), [test.a, frame]);
    test.editor.toggle(test.b);
    assert_eq!(test.editor.selection(), [test.a, test.b]);
}

#[test]
fn a_marquee_selects_what_it_touches() {
    let mut test = test();
    let (a, b) = (test.a, test.b);
    let frame = test.editor.document().pages()[0].children[1];
    // Touches both, but does not surround the frame.
    test.drag((-10.0, -10.0), (210.0, 110.0), Modifiers::NONE);
    assert_eq!(test.editor.selection(), [a, b]);
    // Surrounds the frame.
    test.drag((170.0, 70.0), (510.0, 410.0), Modifiers::NONE);
    assert_eq!(test.editor.selection(), [frame]);
    test.drag((-10.0, 50.0), (10.0, 60.0), SHIFT);
    assert_eq!(test.editor.selection(), [frame, a]);
    test.editor.set_locked(&[a], true);
    test.drag((-10.0, -10.0), (210.0, 110.0), Modifiers::NONE);
    assert_eq!(test.editor.selection(), [b]);
    // A click beside everything selects nothing.
    test.click((-50.0, -50.0), Modifiers::NONE);
    assert!(test.editor.selection().is_empty());
}

#[test]
fn canceling_a_marquee_brings_back_the_selection() {
    let mut test = test();
    test.click((50.0, 50.0), Modifiers::NONE);
    test.editor
        .pointer_down(Point::new(1.0, 1.0), Modifiers::NONE);
    test.editor
        .pointer_move(Point::new(5.0, 5.0), Modifiers::NONE);
    assert!(test.editor.marquee().is_some());
    test.editor.cancel();
    assert_eq!(test.editor.selection(), [test.a]);
}

#[test]
fn alt_drags_a_copy() {
    let alt = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    let mut test = test();
    let (a, b) = (test.a, test.b);
    let before = test.editor.document().clone();
    let screen = |test: &Test, x, y| test.editor.view.to_screen(Point::new(x, y));
    let (start, over, inside) = (
        screen(&test, 50.0, 50.0),
        screen(&test, 50.0, 200.0),
        screen(&test, 250.0, 250.0),
    );
    test.editor.pointer_down(start, Modifiers::NONE);
    test.editor.pointer_move(over, Modifiers::NONE);
    assert_eq!(test.bounds(a).y0, 150.0);
    // Pressing Alt now sends the original back, and releasing it takes it along again.
    test.editor.pointer_move(over, alt);
    let copy = test.editor.selection()[0];
    assert_eq!((test.bounds(a).y0, test.bounds(copy).y0), (0.0, 150.0));
    test.editor.pointer_move(over, Modifiers::NONE);
    assert_eq!(test.editor.selection(), [a]);
    assert!(test.editor.scene().item(copy).is_none());
    test.editor.pointer_move(inside, alt);
    test.editor.pointer_up();
    assert_eq!(test.editor.selection(), [copy]);
    assert_eq!(test.bounds(copy), Rect::new(200.0, 200.0, 300.0, 300.0));
    let parent = |id| test.editor.document().node(id).unwrap().parent;
    assert_eq!(parent(copy), parent(b));
    // Ctrl+D continues with the same distance.
    test.editor.run(Command::Duplicate);
    let next = test.editor.selection()[0];
    assert_eq!(test.bounds(next), Rect::new(400.0, 400.0, 500.0, 500.0));
    test.editor.run(Command::Undo);
    test.editor.run(Command::Undo);
    assert_eq!(test.editor.document().pages(), before.pages());
}

#[test]
fn moving_and_resizing_snap_unless_ctrl_is_held() {
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let mut test = test();
    test.click((50.0, 50.0), Modifiers::NONE);
    // The frame starts at (180, 80). One pixel of the screen is less than one here.
    test.drag((50.0, 50.0), (52.0, 128.0), Modifiers::NONE);
    assert_eq!(test.bounds(test.a), Rect::new(2.0, 80.0, 102.0, 180.0));
    test.drag((102.0, 130.0), (178.0, 130.0), Modifiers::NONE);
    assert_eq!(test.bounds(test.a), Rect::new(2.0, 80.0, 180.0, 180.0));
    test.drag((50.0, 100.0), (50.0, 102.0), ctrl);
    assert_eq!(test.bounds(test.a).y0, 82.0);
    test.drag((50.0, 100.0), (50.0, 101.0), Modifiers::NONE);
}
