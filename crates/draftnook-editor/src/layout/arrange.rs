//! Changing where layers are in the tree.

use std::collections::HashSet;

use draftnook_doc::kurbo::{Affine, Vec2};
use draftnook_doc::{Document, NodeId, Op, PageId, Parent, Prop};

use crate::Editor;

impl Editor {
    /// Puts layers into a parent, in front of the first `index` children there. They keep
    /// their place on the page. Impossible moves do nothing.
    pub fn move_layers(&mut self, nodes: &[NodeId], parent: Parent, index: usize) {
        let ops = self.move_into(nodes, parent, index, Vec2::ZERO);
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

    /// The selection from back to front, without layers inside of other selected ones.
    pub(crate) fn ordered_selection(&self) -> Vec<NodeId> {
        in_page_order(&self.document, self.page, &self.top_selection())
    }

    /// The index in front of everything in this parent.
    pub(crate) fn front_of(&self, parent: Parent) -> usize {
        self.document.children(parent).map_or(0, <[_]>::len)
    }

    /// Moves the selected layers in front of their siblings or behind them.
    pub(crate) fn reorder(&mut self, order: Order) {
        let mut parents = vec![];
        for id in &self.selection {
            if let Some((parent, _)) = self.document.place(*id)
                && !parents.contains(&parent)
            {
                parents.push(parent);
            }
        }
        let mut ops = vec![];
        for parent in parents {
            // Follows what the operations do.
            let mut children = self.document.children(parent).unwrap_or_default().to_vec();
            for (index, node) in reordered(&children, &self.selection, order)
                .into_iter()
                .enumerate()
            {
                if children[index] != node {
                    children.retain(|child| *child != node);
                    children.insert(index, node);
                    ops.push(Op::Move {
                        node,
                        parent,
                        index,
                    });
                }
            }
        }
        self.commit(ops);
    }

    /// The operations for `move_layers`, with an additional movement on the page.
    pub(crate) fn move_into(
        &self,
        nodes: &[NodeId],
        parent: Parent,
        index: usize,
        distance: Vec2,
    ) -> Vec<Op> {
        let nodes = in_page_order(&self.document, self.page, nodes);
        self.move_ops(&nodes, parent, index, distance)
    }

    /// The same for layers of any page. The last one comes to the front.
    pub fn move_ops(
        &self,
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
        for &id in nodes {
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
            // The same place on the page has other coordinates in the new parent.
            let place = document.to_page(node.parent) * node.transform.to_affine(node.size);
            let affine = document.to_page(parent).inverse() * Affine::translate(distance) * place;
            let transform = node.transform.with_affine(affine, node.size);
            ops.push(Op::Set {
                node: id,
                prop: Prop::Transform(transform),
            });
        }
        ops
    }
}

/// Where the selected layers go among their siblings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    Front,
    Forward,
    Backward,
    Back,
}

/// The new order of the children of one parent.
fn reordered(children: &[NodeId], selected: &[NodeId], order: Order) -> Vec<NodeId> {
    let is_selected = |id: &NodeId| selected.contains(id);
    let mut new = children.to_vec();
    match order {
        // Sorting keeps the order of equal ones, and false comes before true.
        Order::Front => new.sort_by_key(is_selected),
        Order::Back => new.sort_by_key(|id| !is_selected(id)),
        // Each one changes places with the next one that is not selected. The front one
        // goes first, so that neighbors move together.
        Order::Forward => {
            for i in (1..new.len()).rev() {
                if is_selected(&new[i - 1]) && !is_selected(&new[i]) {
                    new.swap(i - 1, i);
                }
            }
        }
        Order::Backward => {
            for i in 1..new.len() {
                if is_selected(&new[i]) && !is_selected(&new[i - 1]) {
                    new.swap(i - 1, i);
                }
            }
        }
    }
    new
}

/// Sorts layers from back to front, because a selection has the order of the clicks.
pub(crate) fn in_page_order(document: &Document, page: PageId, nodes: &[NodeId]) -> Vec<NodeId> {
    let nodes: HashSet<_> = nodes.iter().collect();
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
    fn neighbors_change_their_order_together() {
        let mut document = Document::new();
        let [a, b, c, d, e] = [(); 5].map(|()| document.reserve_id());
        let all = [a, b, c, d, e];
        for (order, selected, expected) in [
            (Order::Front, &[a, c][..], [b, d, e, a, c]),
            (Order::Back, &[c, e], [c, e, a, b, d]),
            (Order::Forward, &[b, c], [a, d, b, c, e]),
            (Order::Backward, &[b, c], [b, c, a, d, e]),
            (Order::Forward, &[a, e], [b, a, c, d, e]),
            (Order::Backward, &[a, b, d], [a, b, d, c, e]),
        ] {
            assert_eq!(reordered(&all, selected, order), expected, "{order:?}");
        }
    }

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
