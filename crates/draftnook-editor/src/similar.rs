//! Selects every layer that has something in common with the selected ones.

use draftnook_doc::{Document, Node, NodeId};

use crate::{Command, Editor};

impl Editor {
    /// Layers on the page like the selected ones, with these included. `command` tells
    /// what they have in common.
    pub(crate) fn similar(&self, command: Command) -> Vec<NodeId> {
        let node = |id: &NodeId| Some((*id, self.document.node(*id)?));
        let selected: Vec<_> = self.selection.iter().filter_map(node).collect();
        let items = &self.scene().items;
        let mut found = vec![];
        let mut index = 0;
        while let Some(item) = items.get(index) {
            // Locked layers cannot be selected on the canvas, nor what is inside.
            if item.locked {
                index = item.end;
                continue;
            }
            index += 1;
            let is_similar = |layer| {
                let mut selected = selected.iter();
                selected.any(|other| are_similar(&self.document, command, layer, *other))
            };
            if node(&item.node).is_some_and(is_similar) {
                found.push(item.node);
            }
        }
        found
    }
}

type Layer<'a> = (NodeId, &'a Node);

fn are_similar(
    document: &Document,
    command: Command,
    (id, node): Layer,
    (other_id, other): Layer,
) -> bool {
    match command {
        Command::SelectSameFill => !node.fills.is_empty() && node.fills == other.fills,
        Command::SelectSameStroke => !node.strokes.is_empty() && node.strokes == other.strokes,
        Command::SelectSameStyle => {
            let mut styles = node.styles.iter();
            styles.any(|(kind, style)| other.styles.get(kind) == Some(style))
        }
        Command::SelectSameComponent => {
            let component = component(document, id, node);
            component.is_some() && component == self::component(document, other_id, other)
        }
        _ => false,
    }
}

/// The component that this layer shows, or is.
fn component(document: &Document, id: NodeId, node: &Node) -> Option<NodeId> {
    let instance = document.instance(id).map(|instance| instance.component);
    instance.or(node.component.is_some().then_some(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Op, Parent, Prop, Stroke};

    #[test]
    fn layers_inside_of_instances_are_found_too() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut add = |parent, color| {
            let node = Node::rectangle(parent, "Dot", rect, Color::hex(color));
            document.add_node(node).unwrap()
        };
        let red = add(page, 0xFF0000);
        let (blue, locked) = (add(page, 0x0000FF), add(page, 0xFF0000));
        let button = document
            .add_node(Node::frame(page, "Button", rect))
            .unwrap();
        let dot = Node::rectangle(Parent::Node(button), "Dot", rect, Color::hex(0xFF0000));
        let dot = document.add_node(dot).unwrap();
        let mut editor = Editor::new(document);
        editor.commit(vec![Op::Set {
            node: locked,
            prop: Prop::Locked(true),
        }]);
        editor.select(button);
        editor.run(Command::CreateComponent);
        editor.run(Command::Duplicate);
        let instance = editor.selection[0];
        let inner = editor.document.node(instance).unwrap().children[0];

        editor.run(Command::SelectSameComponent);
        assert_eq!(editor.selection, [button, instance]);
        editor.select(red);
        assert!(!editor.is_enabled(Command::SelectSameStroke));
        assert!(!editor.is_enabled(Command::SelectSameComponent));
        editor.run(Command::SelectSameFill);
        assert_eq!(editor.selection, [red, dot, inner]);

        let strokes = Prop::Strokes(vec![Stroke::border(Color::hex(0), 1.0)]);
        for node in [red, blue] {
            let prop = strokes.clone();
            editor.commit(vec![Op::Set { node, prop }]);
        }
        editor.select(blue);
        editor.run(Command::SelectSameStroke);
        assert_eq!(editor.selection, [red, blue]);
    }
}
