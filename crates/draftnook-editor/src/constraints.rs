//! Layers follow when the frame around them gets another size.

use std::collections::BTreeSet;

use draftnook_doc::kurbo::Size;
use draftnook_doc::{Node, NodeId, Op, Parent, Prop};

use crate::Editor;

impl Editor {
    /// Whether the constraints of a layer have an effect.
    pub fn has_constraints(&self, node: &Node) -> bool {
        let document = &self.document;
        // The layers of a group follow, and not the group.
        if node.kind.is_group() || document.layout_around(node).is_some() {
            return false;
        }
        let mut parent = node.parent;
        while let Parent::Node(id) = parent {
            let Some(node) = document.node(id) else {
                return false;
            };
            if node.is_frame() {
                return true;
            }
            if document.layout_around(node).is_some() {
                return false;
            }
            parent = node.parent;
        }
        false
    }

    /// What has to happen before the operations: all layers inside of a resized frame get
    /// new places, except for those that already have one.
    pub(crate) fn follow_frames(&self, new: &[Op]) -> Vec<Op> {
        let mut ops = self.settled_frames(new);
        let mut placed = BTreeSet::new();
        let mut open = vec![];
        for op in new {
            if let Op::Set { node, prop } = op {
                match prop {
                    Prop::Size(size) => {
                        placed.insert(*node);
                        open.push((*node, *size));
                    }
                    Prop::Transform(_) => _ = placed.insert(*node),
                    _ => {}
                }
            }
        }
        while let Some((id, size)) = open.pop() {
            let Some(old) = self.saved_frame(id).filter(|old| old.size != size) else {
                continue;
            };
            for (id, transform, size) in self.document.followed(id, old.size, size) {
                let Some(node) = self.document.node(id).filter(|_| !placed.contains(&id)) else {
                    continue;
                };
                if node.transform != transform {
                    let prop = Prop::Transform(transform);
                    ops.push(Op::Set { node: id, prop });
                }
                if node.size != size {
                    let prop = Prop::Size(size);
                    ops.push(Op::Set { node: id, prop });
                    open.push((id, size));
                }
            }
        }
        ops
    }

    /// A variable or an auto layout can give a frame another size than the saved one, and
    /// the saved places belong to the saved size. Before a layer gets a new place, both
    /// become what is on the screen.
    fn settled_frames(&self, new: &[Op]) -> Vec<Op> {
        let mut open = vec![];
        for op in new {
            match op {
                Op::Set { node, prop } => {
                    let is_place = matches!(
                        prop,
                        Prop::Transform(_)
                            | Prop::Size(_)
                            | Prop::Constraints(_)
                            | Prop::Absolute(_)
                            | Prop::Layout(_)
                    );
                    if is_place {
                        open.push(*node);
                    }
                }
                Op::Insert { parent, .. } => open.extend(node_of(*parent)),
                Op::Move { node, parent, .. } => {
                    open.push(*node);
                    open.extend(node_of(*parent));
                }
                _ => {}
            }
        }
        // The frames around a frame decide about its place, so they count too.
        let mut frames = BTreeSet::new();
        while let Some(id) = open.pop() {
            if frames.insert(id) {
                open.extend(self.document.node(id).and_then(|node| node_of(node.parent)));
            }
        }
        let is_other = |id: &NodeId, size: Size| {
            let saved = self.source.node(*id);
            saved.is_some_and(|saved| saved.size != size)
        };
        let mut open: Vec<_> = frames
            .into_iter()
            .filter(|id| {
                let shown = self.saved_frame(*id);
                shown.is_some_and(|shown| is_other(id, shown.size))
            })
            .collect();
        let mut ops = vec![];
        let mut done = BTreeSet::new();
        while let Some(id) = open.pop() {
            let Some(frame) = self.saved_frame(id).filter(|_| done.insert(id)) else {
                continue;
            };
            let inside = self.document.followed(id, frame.size, frame.size);
            if inside.is_empty() && frame.auto_layout().is_some() {
                continue;
            }
            let prop = Prop::Size(frame.size);
            ops.push(Op::Set { node: id, prop });
            for (id, transform, size) in inside {
                for prop in [Prop::Transform(transform), Prop::Size(size)] {
                    ops.push(Op::Set { node: id, prop });
                }
                open.push(id);
            }
        }
        ops
    }

    /// A frame of the document itself. Instances calculate the places inside of them.
    fn saved_frame(&self, id: NodeId) -> Option<&Node> {
        let node = self.document.node(id)?;
        (node.is_frame() && self.document.origin(id).is_none()).then_some(node)
    }
}

fn node_of(parent: Parent) -> Option<NodeId> {
    match parent {
        Parent::Node(id) => Some(id),
        Parent::Page(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{
        AutoLayout, Color, Component, Constraint, Direction, Document, Instance, NodeKind, Sizing,
        Transform,
    };

    const SIZE: Size = Size::new(100.0, 100.0);

    /// A row of 300 with a card, and a layer in the card that keeps its distance to the
    /// right and becomes as high as the card.
    fn example() -> (Editor, NodeId, NodeId, NodeId) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut row = Node::frame(page, "Row", Rect::new(0.0, 0.0, 300.0, 100.0));
        row.layout = Some(AutoLayout::new(Direction::Row));
        let row = document.add_node(row).unwrap();
        let card = Node::frame(Parent::Node(row), "Card", SIZE.to_rect());
        let card = document.add_node(card).unwrap();
        let rect = Rect::new(60.0, 10.0, 90.0, 90.0);
        let mut layer = Node::rectangle(Parent::Node(card), "Layer", rect, Color::hex(0));
        layer.constraints = [Constraint::End, Constraint::Both];
        let layer = document.add_node(layer).unwrap();
        (Editor::new(document), row, card, layer)
    }

    fn set(node: NodeId, prop: Prop) -> Op {
        Op::Set { node, prop }
    }

    fn place(document: &Document, id: NodeId) -> Rect {
        let node = document.node(id).unwrap();
        Rect::from_origin_size(node.transform.position, node.size)
    }

    #[test]
    fn a_drag_to_nothing_and_back_changes_nothing() {
        let (mut editor, _, card, layer) = example();
        let before = editor.document.clone();
        for (size, expected) in [
            (Size::new(0.0, 0.0), Rect::new(-40.0, 10.0, -10.0, 10.0)),
            (
                Size::new(200.0, 150.0),
                Rect::new(160.0, 10.0, 190.0, 140.0),
            ),
            (SIZE, place(&before, layer)),
        ] {
            editor.preview(vec![set(card, Prop::Size(size))]);
            assert_eq!(place(editor.preview.as_ref().unwrap(), layer), expected);
        }
        let size = Prop::Size(Size::new(200.0, 150.0));
        editor.commit(vec![set(card, size)]);
        assert_eq!(
            place(&editor.source, layer),
            Rect::new(160.0, 10.0, 190.0, 140.0)
        );
        editor.run(Command::Undo);
        assert_eq!(editor.document, before);
    }

    #[test]
    fn layers_follow_a_frame_that_fills_its_layout() {
        let (mut editor, row, card, layer) = example();
        let fill = Prop::Sizing([Sizing::Fill, Sizing::Fixed]);
        editor.commit(vec![set(card, fill)]);
        assert_eq!(
            place(&editor.document, layer),
            Rect::new(260.0, 10.0, 290.0, 90.0)
        );
        // The calculated place is not saved, until someone moves the layer.
        assert_eq!(place(&editor.source, layer).x0, 60.0);
        let moved = Prop::Transform(Transform::at((200.0, 10.0).into()));
        editor.commit(vec![set(layer, moved)]);
        assert_eq!(place(&editor.document, layer).x0, 200.0);
        let size = Prop::Size(Size::new(500.0, 100.0));
        editor.commit(vec![set(row, size)]);
        assert_eq!(place(&editor.document, layer).x0, 400.0);
        assert_eq!(editor.document.node(card).unwrap().sizing[0], Sizing::Fill);
    }

    #[test]
    fn instances_calculate_the_places_inside() {
        let (mut editor, row, card, layer) = example();
        let component = Prop::Component(Some(Component::default()));
        editor.commit(vec![set(card, component)]);
        let page = editor.source.node(row).unwrap().parent;
        let kind = NodeKind::Instance(Instance::new(card));
        let instance = Node::new(page, "Card", SIZE.to_rect(), kind);
        let instance = editor.source.add_node(instance).unwrap();
        editor.refresh();
        editor.commit(vec![set(instance, Prop::Size(Size::new(150.0, 120.0)))]);
        let inside = editor.document.id_inside(instance, &[layer]);
        let expected = Rect::new(110.0, 10.0, 140.0, 110.0);
        assert_eq!(place(&editor.document, inside), expected);
        assert_eq!(place(&editor.document, layer).x0, 60.0);
    }
}
