//! Values that come from variables.

use draftnook_doc::{Color, Modes, VariableId, VariableValue};

use crate::Editor;

impl Editor {
    /// What a variable is worth for the selected layers.
    pub fn variable_value(&self, id: VariableId) -> Option<&VariableValue> {
        self.document.variable_value(id, &Modes::new())
    }

    /// The color of a variable, which stays connected to it.
    pub fn variable_color(&self, id: VariableId) -> Option<Color> {
        match self.variable_value(id)? {
            VariableValue::Color(color) => Some(Color {
                variable: Some(id),
                ..*color
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{
        Collection, Document, Fill, Mode, Node, NodeId, Op, Parent, Prop, Variable, VariableKind,
    };

    fn set(editor: &mut Editor, node: NodeId, prop: Prop) {
        editor.commit(vec![Op::Set { node, prop }]);
    }

    fn color_variable(editor: &mut Editor, color: Color) -> Collection {
        let mode = editor.source.reserve_mode_id();
        let variable = Variable {
            id: editor.source.reserve_variable_id(),
            name: "surface/card".to_owned(),
            kind: VariableKind::Color,
            values: [(mode, VariableValue::Color(color))].into(),
        };
        let name = "Light".to_owned();
        Collection {
            id: editor.source.reserve_collection_id(),
            name: "Colors".to_owned(),
            modes: vec![Mode { id: mode, name }],
            variables: vec![variable],
        }
    }

    #[test]
    fn all_bound_layers_follow_a_variable() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut add = |parent| {
            let node = Node::rectangle(parent, "Card", rect, Color::hex(0));
            document.add_node(node).unwrap()
        };
        let [first, second] = [add(page), add(page)];
        let mut editor = Editor::new(document);
        let red = Color::hex(0xFF0000);
        let mut colors = color_variable(&mut editor, red);
        editor.commit(vec![Op::SetCollections(vec![colors.clone()])]);
        let bound = editor.variable_color(colors.variables[0].id).unwrap();
        for id in [first, second] {
            set(&mut editor, id, Prop::Fills(vec![Fill::solid(bound)]));
        }
        let shown = |editor: &Editor, id| editor.document.node(id).unwrap().fills[0].color();
        let blue = Color::hex(0x0000FF);
        for value in colors.variables[0].values.values_mut() {
            *value = VariableValue::Color(blue);
        }
        editor.commit(vec![Op::SetCollections(vec![colors])]);
        for id in [first, second] {
            assert_eq!(shown(&editor, id).unwrap().plain(), blue);
        }
        // Replacing the color by hand ends the connection.
        editor.selection = vec![first];
        editor.commit(editor.replace_color(shown(&editor, first).unwrap(), red));
        assert_eq!(shown(&editor, first), Some(red));
        // Without the variable, the last known value counts.
        editor.commit(vec![Op::SetCollections(vec![])]);
        assert_eq!(shown(&editor, second).unwrap().plain(), red);
    }
}
