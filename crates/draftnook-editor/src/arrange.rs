//! Changing where layers are in the tree.

use draftnook_doc::kurbo::{Affine, Vec2};
use draftnook_doc::{Document, NodeId, Op, PageId, Parent, Prop};
use draftnook_scene::Scene;

use crate::Editor;

impl Editor {
    /// Puts layers into a parent, in front of the first `index` children there. They keep
    /// their place on the page. Impossible moves do nothing.
    pub fn move_layers(&mut self, nodes: &[NodeId], parent: Parent, index: usize) {
        let ops = self.move_into(self.scene(), nodes, parent, index, Vec2::ZERO);
        self.commit(ops);
    }

    /// Shows or hides layers.
    pub fn set_visible(&mut self, nodes: &[NodeId], visible: bool) {
        self.set_all(nodes, &Prop::Visible(visible));
    }

    pub fn set_locked(&mut self, nodes: &[NodeId], locked: bool) {
        self.set_all(nodes, &Prop::Locked(locked));
    }

    fn set_all(&mut self, nodes: &[NodeId], prop: &Prop) {
        let ops = nodes.iter().map(|node| Op::Set {
            node: *node,
            prop: prop.clone(),
        });
        self.commit(ops.collect());
    }

    /// The operations for `move_layers`, with an additional movement on the page.
    pub(crate) fn move_into(
        &self,
        scene: &Scene,
        nodes: &[NodeId],
        parent: Parent,
        index: usize,
        distance: Vec2,
    ) -> Vec<Op> {
        let document = &self.document;
        let Some(children) = document.children(parent) else {
            return vec![];
        };
        let into_itself = |id: &NodeId| matches!(parent, Parent::Node(parent) if document.with_descendants(*id).contains(&parent));
        if nodes.iter().any(into_itself) {
            return vec![];
        }

        // Follows what the operations do to the children, to know every index.
        let mut children = children.to_vec();
        let before = children.iter().take(index).rev();
        let mut previous = before.copied().find(|id| !nodes.contains(id));
        let mut ops = vec![];
        for id in in_page_order(document, self.page, nodes) {
            let (Some(node), Some(old)) = (document.node(id), document.place(id)) else {
                continue;
            };
            let old_index = children.iter().position(|child| *child == id);
            children.retain(|child| *child != id);
            let index = previous
                .and_then(|previous| children.iter().position(|child| *child == previous))
                .map_or(0, |position| position + 1);
            children.insert(index, id);
            previous = Some(id);
            if old.0 != parent || old_index != Some(index) {
                ops.push(Op::Move {
                    node: id,
                    parent,
                    index,
                });
            }
            if old.0 == parent && distance == Vec2::ZERO {
                continue;
            }
            // The same place on the page has other coordinates in the new parent. Hidden
            // layers have no place on the page, so they keep their coordinates.
            let (Some(to_page), Some(item)) = (transform_of(scene, parent), scene.item(id)) else {
                continue;
            };
            let affine = to_page.inverse() * Affine::translate(distance) * item.transform;
            let transform = node.transform.with_affine(affine, node.size);
            ops.push(Op::Set {
                node: id,
                prop: Prop::Transform(transform),
            });
        }
        ops
    }
}

/// Converts coordinates inside the parent into coordinates of the page.
fn transform_of(scene: &Scene, parent: Parent) -> Option<Affine> {
    match parent {
        Parent::Page(_) => Some(Affine::IDENTITY),
        Parent::Node(id) => Some(scene.item(id)?.transform),
    }
}

/// Sorts layers from back to front, because a selection has the order of the clicks.
pub(crate) fn in_page_order(document: &Document, page: PageId, nodes: &[NodeId]) -> Vec<NodeId> {
    let mut waiting = vec![Parent::Page(page)];
    let mut found = vec![];
    while let Some(parent) = waiting.pop() {
        if let Parent::Node(id) = parent
            && nodes.contains(&id)
        {
            found.push(id);
        }
        // The last one in the list is the next one, so the order is reversed here.
        let children = document.children(parent).unwrap_or_default().iter().rev();
        waiting.extend(children.map(|id| Parent::Node(*id)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Node};

    #[test]
    fn layers_keep_their_place_on_the_page() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let frame = Node::frame(page, "Frame", Rect::new(100.0, 0.0, 200.0, 100.0));
        let frame = document.add_node(frame).unwrap();
        let mut add = |x| {
            let rect = Rect::new(x, 0.0, x + 10.0, 10.0);
            let node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
            document.add_node(node).unwrap()
        };
        let [a, b, c] = [0.0, 20.0, 40.0].map(&mut add);
        let mut editor = Editor::new(document);
        let children = |editor: &Editor, parent| editor.document.children(parent).unwrap().to_vec();

        // The order of the list does not matter, and moving twice changes nothing.
        editor.move_layers(&[c, a], page, 0);
        assert_eq!(children(&editor, page), [a, c, frame, b]);
        editor.move_layers(&[a, c], page, 2);
        assert_eq!(children(&editor, page), [a, c, frame, b]);
        editor.run(Command::Undo);
        assert_eq!(children(&editor, page), [frame, a, b, c]);
        assert!(!editor.is_enabled(Command::Undo));

        editor.move_layers(&[a, b], Parent::Node(frame), 0);
        assert_eq!(children(&editor, Parent::Node(frame)), [a, b]);
        let bounds = editor.scene().item(b).unwrap().bounds();
        assert_eq!(bounds, Rect::new(20.0, 0.0, 30.0, 10.0));

        editor.move_layers(&[frame], Parent::Node(frame), 0);
        editor.move_layers(&[frame], Parent::Node(a), 0);
        assert_eq!(children(&editor, page), [frame, c]);
    }
}
