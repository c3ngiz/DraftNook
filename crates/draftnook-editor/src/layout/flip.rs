//! Mirroring layers, and other changes of a place on the page that keep every size.

use draftnook_doc::kurbo::Affine;
use draftnook_doc::{Op, Transform};

use crate::Editor;
use crate::layout::group::place;

impl Editor {
    /// The operations that mirror the selection at the middle of the box around it.
    pub fn flip(&self, horizontal: bool) -> Vec<Op> {
        let bounds = self.selected_items().map(|item| item.bounds());
        let Some(bounds) = bounds.reduce(|all, item| all.union(item)) else {
            return vec![];
        };
        let center = bounds.center().to_vec2();
        let mirror = match horizontal {
            true => Affine::FLIP_X,
            false => Affine::FLIP_Y,
        };
        let mirror = Affine::translate(center) * mirror * Affine::translate(-center);
        self.change_places(mirror, !horizontal)
    }

    /// `change` moves, turns or mirrors the page, and the selection with it. A vertical
    /// flip could also be written as a horizontal one and half a turn. `flips_y` decides.
    pub(crate) fn change_places(&self, change: Affine, flips_y: bool) -> Vec<Op> {
        let ops = self.top_selection().into_iter().filter_map(|id| {
            let node = self.document.measured(id)?;
            let parent = self.document.to_page(node.parent);
            let old = parent * node.transform.to_affine(node.size);
            let new = parent.inverse() * change * old;
            let start = Transform {
                flip_y: node.transform.flip_y ^ flips_y,
                ..node.transform
            };
            let transform = start.with_affine(new, node.size);
            Some(place(&self.document, id, transform, node.size))
        });
        ops.flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::{Point, Rect};
    use draftnook_doc::{Color, Document, Node, NodeKind, Parent};

    #[test]
    fn flipping_twice_is_the_original() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let group = Node::new(page, "Group", Rect::ZERO, NodeKind::Group);
        let group = document.add_node(group).unwrap();
        let mut add = |parent, x: f64, rotation: f64| {
            let rect = Rect::new(x, 0.0, x + 40.0, 20.0);
            let mut node = Node::rectangle(parent, "Rectangle", rect, Color::hex(0));
            node.transform = node.transform.with_rotation(rotation);
            document.add_node(node).unwrap()
        };
        let plain = add(page, 0.0, 0.0);
        let turned = add(page, 60.0, 30.0);
        add(Parent::Node(group), 120.0, 0.0);
        add(Parent::Node(group), 160.0, 45.0);
        let mut editor = Editor::new(document);
        editor.selection = vec![plain, turned, group];
        let before = editor.document.clone();
        let corner = |editor: &Editor| {
            let item = editor.scene().item(plain).unwrap();
            item.transform * Point::ZERO
        };
        let right = editor.selection_box().unwrap();
        let right = right.transform * Point::new(right.size.width, 0.0);
        for command in [Command::FlipHorizontal, Command::FlipVertical] {
            editor.run(command);
            let node = editor.document.node(plain).unwrap();
            assert_eq!(node.transform.rotation, 0.0);
            assert_ne!(editor.document, before);
            if command == Command::FlipHorizontal {
                assert!((corner(&editor).x - right.x).abs() < 1e-6);
                let node = editor.document.node(turned).unwrap();
                assert_eq!(node.transform.rotation, -30.0);
            }
            editor.run(command);
            for (id, old) in before.nodes() {
                let new = editor.document.node(id).unwrap().transform;
                let moved = new.position.distance(old.transform.position);
                assert!(moved < 1e-6, "{moved}");
                assert_eq!(new.rotation, old.transform.rotation);
                let flips = |transform: Transform| (transform.flip_x, transform.flip_y);
                assert_eq!(flips(new), flips(old.transform));
            }
        }
    }
}
