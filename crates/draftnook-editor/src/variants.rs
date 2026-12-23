//! Sets of components, and choosing between their variants.

use draftnook_doc::kurbo::{Size, Vec2};
use draftnook_doc::{Color, Component, NodeId, NodeKind, Op, Prop, Stroke, combined_names};

use crate::Editor;
use crate::arrange::in_page_order;

/// The free space around the variants of a set.
const MARGIN: f64 = 20.0;

impl Editor {
    pub(crate) fn can_combine_variants(&self) -> bool {
        let is_single = |id: &NodeId| {
            let is_component = self
                .document
                .node(*id)
                .is_some_and(|node| node.component.is_some());
            is_component && self.document.set_of(*id).is_none()
        };
        self.selection.len() > 1 && self.selection.iter().all(is_single)
    }

    /// The selected components become variants of one set.
    pub(crate) fn combine_variants(&mut self) {
        let nodes = in_page_order(&self.document, self.page, &self.top_selection());
        let nodes: Vec<_> = nodes
            .into_iter()
            .filter_map(|id| Some((id, self.document.node(id)?.name.clone())))
            .collect();
        let names: Vec<_> = nodes.iter().map(|(_, name)| name.as_str()).collect();
        let (name, variants) = combined_names(&names);
        self.wrap_selection(NodeKind::Frame { clip: false });
        let &[set] = &self.selection[..] else {
            return;
        };
        let Some(frame) = self.source.node(set).cloned() else {
            return;
        };
        let mut transform = frame.transform;
        transform.position -= Vec2::new(MARGIN, MARGIN);
        let props = [
            Prop::Name(name),
            Prop::ComponentSet(Some(Component::default())),
            Prop::Transform(transform),
            Prop::Size(frame.size + Size::new(2.0 * MARGIN, 2.0 * MARGIN)),
            Prop::Fills(vec![]),
            Prop::Strokes(vec![Stroke::solid(Color::hex(0x6D28D9), 1.0)]),
        ];
        let mut ops: Vec<_> = props
            .into_iter()
            .map(|prop| Op::Set { node: set, prop })
            .collect();
        for ((node, _), name) in nodes.into_iter().zip(variants) {
            let Some(mut transform) = self.source.node(node).map(|node| node.transform) else {
                continue;
            };
            transform.position += Vec2::new(MARGIN, MARGIN);
            ops.extend(
                [Prop::Name(name), Prop::Transform(transform)].map(|prop| Op::Set { node, prop }),
            );
        }
        self.change(ops, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::{Point, Rect};
    use draftnook_doc::{Document, Node, Parent};

    /// Two buttons that became a set.
    fn example() -> (Editor, NodeId, [NodeId; 2]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let ids = [("Button/Small", 0.0), ("Button/Large", 100.0)].map(|(name, x)| {
            let mut node = Node::frame(page, name, Rect::new(x, 0.0, x + 80.0, 30.0));
            node.component = Some(Component::default());
            document.add_node(node).unwrap()
        });
        let mut editor = Editor::new(document);
        editor.select(ids[0]);
        editor.toggle(ids[1]);
        editor.run(Command::CombineVariants);
        let set = editor.selection[0];
        (editor, set, ids)
    }

    #[test]
    fn components_become_a_set_in_one_step() {
        let (mut editor, set, ids) = example();
        let node = editor.document.node(set).unwrap();
        assert_eq!(
            (node.name.as_str(), &node.children[..]),
            ("Button", &ids[..])
        );
        assert_eq!(node.size, Size::new(220.0, 70.0));
        assert_eq!(editor.document.set_of(ids[1]), Some(set));
        // On the page, nothing has moved.
        let place = editor.document.to_page(Parent::Node(ids[1]));
        assert_eq!(place * Point::ZERO, Point::new(100.0, 0.0));
        for command in [Command::CombineVariants, Command::CreateComponent] {
            assert!(!editor.is_enabled(command));
        }
        // A copy of a variant is an instance with the name of the set.
        editor.select(ids[1]);
        editor.run(Command::Duplicate);
        assert_eq!(
            editor.document.node(editor.selection[0]).unwrap().name,
            "Button"
        );
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert!(editor.document.node(set).is_none());
        assert_eq!(editor.document.node(ids[0]).unwrap().name, "Button/Small");
    }
}
