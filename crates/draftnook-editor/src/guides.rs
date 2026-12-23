//! The layout guides of frames on the canvas.

use draftnook_doc::LayoutGuide;
use draftnook_doc::kurbo::Point;
use draftnook_scene::SceneItem;

use crate::Editor;

impl Editor {
    /// Everything that is on the canvas with its layout guides, unless they are hidden.
    pub fn guided_frames(&self) -> impl Iterator<Item = (&SceneItem, &LayoutGuide)> {
        let items = self.scene().items.iter().filter(|_| !self.hides_guides);
        items.flat_map(|item| {
            let node = self.shown().node(item.node);
            let guides = node.filter(|node| node.is_frame());
            let guides = guides.into_iter().flat_map(|node| &node.guides);
            guides
                .filter(|guide| guide.visible)
                .map(move |guide| (item, guide))
        })
    }

    /// Horizontal and vertical places on the page where a layer in this frame can snap.
    pub(crate) fn guide_edges(&self, frame: &SceneItem) -> [Vec<f64>; 2] {
        let [a, b, c, d, ..] = frame.transform.as_coeffs();
        let mut edges = [vec![], vec![]];
        // The lines of a turned frame are not in line with anything.
        if b.abs() > 1e-6 || c.abs() > 1e-6 || a == 0.0 || d == 0.0 {
            return edges;
        }
        let guides = self.guided_frames();
        for (_, guide) in guides.filter(|(item, _)| item.node == frame.node) {
            let [x, y] = guide.lines(frame.size);
            let place = |x, y| frame.transform * Point::new(x, y);
            edges[0].extend(x.into_iter().map(|x| place(x, 0.0).x));
            edges[1].extend(y.into_iter().map(|y| place(0.0, y).y));
        }
        edges
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers, Tool};
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Document, Node, Parent, Prop};

    #[test]
    fn a_layer_snaps_to_a_column_while_they_are_visible() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Frame", Rect::new(100.0, 0.0, 500.0, 300.0));
        // The first of four columns goes from 116 to 196.
        frame = frame.with(Prop::Guides(vec![LayoutGuide::NEW]));
        document.add_node(frame).unwrap();
        let mut editor = Editor::new(document);
        for (expected, command) in [
            (Rect::new(116.0, 100.0, 196.0, 120.0), Command::ToggleGuides),
            (Rect::new(114.0, 100.0, 198.0, 120.0), Command::ToggleGuides),
        ] {
            editor.tool = Tool::Rectangle;
            editor.pointer_down((114.0, 100.0).into(), Modifiers::NONE);
            editor.pointer_move((198.0, 120.0).into(), Modifiers::NONE);
            editor.pointer_up();
            let bounds = editor.scene().items.last().unwrap().bounds();
            assert_eq!(bounds, expected);
            editor.run(command);
            editor.run(Command::Undo);
        }
    }
}
