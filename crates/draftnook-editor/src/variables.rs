//! Values that come from variables.

use draftnook_doc::{
    BindTarget, Color, Document, NodeKind, Op, OpError, Prop, Sizing, VariableId, VariableValue,
    sizing_of,
};
use draftnook_scene::fitted;

use crate::{Editor, LoadedLibrary};

impl Editor {
    /// Connects these properties of the selected layers to a variable, or separates them.
    /// Then they keep their current value.
    pub fn bind(&self, targets: &[BindTarget], variable: Option<VariableId>) -> Vec<Op> {
        let mut ops = vec![];
        if variable.is_some() {
            // The size would have no effect if the layer followed its content.
            for (axis, target) in [BindTarget::Width, BindTarget::Height].iter().enumerate() {
                if targets.contains(target) {
                    ops.extend(self.set_sizing(axis, Sizing::Fixed));
                }
            }
        }
        for id in &self.selection {
            let node = self.document.node(*id);
            let Some(mut node) = node.cloned() else {
                continue;
            };
            for target in targets {
                let Some(value) = target.value(&node) else {
                    continue;
                };
                if variable.is_none()
                    && let Some(prop) = target.prop(&node, &value)
                {
                    node = node.with(prop.clone());
                    ops.push(Op::Set { node: *id, prop });
                }
                let prop = Prop::Binding(*target, variable);
                ops.push(Op::Set { node: *id, prop });
            }
        }
        ops
    }

    /// Whoever changes a value by hand wants to keep it, so it no longer follows its
    /// variable.
    pub(crate) fn without_bindings(&self, op: Op) -> Vec<Op> {
        let mut ops = vec![op];
        if let Op::Set { node: id, prop } = &ops[0]
            && !matches!(prop, Prop::Binding(..) | Prop::Style(..))
            && let Some(old) = self.document.node(*id)
            && !(old.bindings.is_empty() && old.styles.is_empty())
        {
            let (id, new) = (*id, old.with(prop.clone()));
            // Hugging or filling needs another size than that of a variable.
            let is_fixed = |axis: usize| sizing_of(&new)[axis] == Sizing::Fixed;
            for kind in old.styles.keys() {
                if kind.value(old) != kind.value(&new) {
                    let prop = Prop::Style(*kind, None);
                    ops.push(Op::Set { node: id, prop });
                }
            }
            for target in old.bindings.keys() {
                let is_free = match target {
                    BindTarget::Width => !is_fixed(0),
                    BindTarget::Height => !is_fixed(1),
                    _ => false,
                };
                if is_free || target.value(old) != target.value(&new) {
                    let prop = Prop::Binding(*target, None);
                    ops.push(Op::Set { node: id, prop });
                }
            }
        }
        ops
    }

    /// A variable can change what a text says or how large it is. Then its layer needs
    /// another size, like after typing.
    pub(crate) fn fit_bound_texts(
        &self,
        document: &mut Document,
        ops: &mut Vec<Op>,
    ) -> Result<(), OpError> {
        let texts = document.bound_texts();
        if texts.is_empty() {
            return Ok(());
        }
        let resolved = document.resolved();
        for id in texts {
            let Some(node) = resolved.node(id) else {
                continue;
            };
            let NodeKind::Text(content) = &node.kind else {
                continue;
            };
            if let Some((transform, size)) = fitted(&self.fonts, node, content) {
                for prop in [Prop::Size(size), Prop::Transform(transform)] {
                    let op = Op::Set { node: id, prop };
                    document.apply(op.clone())?;
                    ops.push(op);
                }
            }
        }
        Ok(())
    }

    /// What a variable is worth for the selected layers.
    pub fn variable_value(&self, id: VariableId) -> Option<&VariableValue> {
        let first = self.selection.first();
        let modes = first.map(|id| self.document.modes_at(*id));
        let modes = modes.unwrap_or_default();
        let others = self.libraries().iter().map(LoadedLibrary::document);
        let mut documents = [&self.document].into_iter().chain(others);
        documents.find_map(|document| document.variable_value(id, &modes))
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
        Collection, Fill, Mode, Node, NodeId, Parent, TextAlign, TextContent, Variable,
        VariableKind,
    };

    fn set(editor: &mut Editor, node: NodeId, prop: Prop) {
        editor.commit(vec![Op::Set { node, prop }]);
    }

    fn collection(editor: &mut Editor, kind: VariableKind, value: VariableValue) -> Collection {
        let mode = editor.source.reserve_mode_id();
        let variable = Variable {
            id: editor.source.reserve_variable_id(),
            name: "surface/card".to_owned(),
            kind,
            values: [(mode, value)].into(),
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
        let kind = VariableKind::Color;
        let mut colors = collection(&mut editor, kind, VariableValue::Color(red));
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

    #[test]
    fn a_text_follows_its_variables_until_it_is_changed() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let content = TextContent {
            align: TextAlign::Right,
            ..TextContent::new("One")
        };
        let rect = Rect::new(100.0, 0.0, 100.0, 0.0);
        let node = Node::new(page, "Text", rect, NodeKind::Text(content));
        let id = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        editor.select(id);
        let node = |editor: &Editor| editor.document.node(id).unwrap().clone();
        let (text, number) = (VariableKind::Text, VariableKind::Number);
        let words = VariableValue::Text("One and two".to_owned());
        let words = collection(&mut editor, text, words);
        let size = collection(&mut editor, number, VariableValue::Number(40.0));
        let ids = [&words, &size].map(|all| all.variables[0].id);
        editor.commit(vec![Op::SetCollections(vec![words, size])]);

        editor.commit(editor.bind(&[BindTarget::Content], Some(ids[0])));
        let wide = node(&editor);
        assert_eq!(editor.text(id).unwrap().text, "One and two");
        assert!(wide.size.width > 40.0);
        editor.commit(editor.bind(&[BindTarget::FontSize], Some(ids[1])));
        let large = node(&editor);
        assert!(large.size.width > 2.0 * wide.size.width);
        // The right side stays where it was, also after moving it.
        let right = |node: &Node| node.transform.position.x + node.size.width;
        assert!((right(&large) - 100.0).abs() < 1e-6);
        let mut transform = large.transform;
        transform.position.x += 10.0;
        set(&mut editor, id, Prop::Transform(transform));
        assert!((right(&node(&editor)) - 110.0).abs() < 1e-6);
        assert_eq!(node(&editor).bindings.len(), 2);

        // Another font size only ends that connection.
        let mut content = editor.text(id).unwrap().clone();
        content.size = 12.0;
        set(&mut editor, id, Prop::Kind(NodeKind::Text(content)));
        assert_eq!(editor.text(id).unwrap().size, 12.0);
        let bound: Vec<_> = node(&editor).bindings.into_keys().collect();
        assert_eq!(bound, [BindTarget::Content]);
        // Separating keeps the value.
        editor.commit(editor.bind(&[BindTarget::Content], None));
        assert!(node(&editor).bindings.is_empty());
        assert_eq!(editor.text(id).unwrap().text, "One and two");
    }

    #[test]
    fn a_bound_size_replaces_hugging() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let content = NodeKind::Text(TextContent::new("One"));
        let text = document.add_node(Node::new(page, "Text", Rect::ZERO, content));
        let text = text.unwrap();
        let mut editor = Editor::new(document);
        let kind = VariableKind::Number;
        let size = collection(&mut editor, kind, VariableValue::Number(300.0));
        let id = size.variables[0].id;
        editor.commit(vec![Op::SetCollections(vec![size])]);
        editor.select(text);
        editor.commit(editor.bind(&[BindTarget::Width], Some(id)));
        let width = |editor: &Editor| editor.document.node(text).unwrap().size.width;
        assert_eq!(width(&editor), 300.0);
        editor.commit(editor.set_sizing(0, Sizing::Hug));
        assert!(width(&editor) < 100.0);
        assert!(editor.document.node(text).unwrap().bindings.is_empty());
    }
}
