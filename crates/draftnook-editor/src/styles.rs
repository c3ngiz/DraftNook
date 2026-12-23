//! Styles: creating them from a layer, using them, and changing them.

use std::borrow::Cow;

use draftnook_doc::{NodeId, Op, Prop, Style, StyleId, StyleKind};

use crate::{Edit, Editor, Layers};

impl Editor {
    /// The first selected layer is the model. All selected ones use the new style.
    pub fn create_style(&mut self, kind: StyleKind, name: &str) {
        let value = self.layers().first().and_then(|node| kind.value(node));
        let Some(value) = value else {
            return;
        };
        let id = self.source.reserve_style_id();
        let name = self.free_style_name(kind, None, name);
        let mut styles = self.document.styles().to_vec();
        styles.push(Style { id, name, value });
        let mut ops = vec![Op::SetStyles(styles)];
        ops.extend(self.use_style(kind, Some(id)));
        self.commit(ops);
    }

    /// Without a style, the layers keep their look.
    pub fn use_style(&self, kind: StyleKind, style: Option<StyleId>) -> Vec<Op> {
        let mut ops = vec![];
        for id in &self.selection {
            let Some(node) = self.document.node(*id) else {
                continue;
            };
            let Some(value) = kind.value(node) else {
                continue;
            };
            let values = value.prop(node).filter(|_| style.is_none());
            let props = values.into_iter().chain([Prop::Style(kind, style)]);
            ops.extend(props.map(|prop| Op::Set { node: *id, prop }));
        }
        ops
    }

    pub fn rename_style(&mut self, id: StyleId, name: &str) {
        let mut styles = self.document.styles().to_vec();
        if let Some(style) = styles.iter_mut().find(|style| style.id == id) {
            style.name = self.free_style_name(style.value.kind(), Some(id), name);
            self.commit(vec![Op::SetStyles(styles)]);
        }
    }

    /// Adds a number if another style has this name.
    fn free_style_name(&self, kind: StyleKind, own: Option<StyleId>, name: &str) -> String {
        let name = match name.trim() {
            "" => "Style",
            name => name,
        };
        let is_free = |name: &String| {
            let mut others = self.document.styles().iter();
            !others.any(|style| {
                style.value.kind() == kind && Some(style.id) != own && style.name == *name
            })
        };
        let numbered = (2..).map(|number| format!("{name} {number}"));
        let mut names = [name.to_owned()].into_iter().chain(numbered);
        names.find(is_free).unwrap_or_default()
    }

    /// A style as if it were a selected layer. So the controls for layers can show it, and
    /// `change_style` turns their edits into changes of the style.
    pub fn layers_of_style(&self, id: StyleId) -> Option<Layers<'_>> {
        Some(Layers {
            saved: vec![(NodeId::default(), Cow::Owned(self.document.sample_of(id)?))],
            shown: vec![Cow::Owned(self.shown().sample_of(id)?)],
            editor: self,
            is_style: true,
        })
    }

    pub fn change_style(&self, id: StyleId, edit: Edit) -> Edit {
        let mut styles = self.document.styles().to_vec();
        let style = styles.iter_mut().find(|style| style.id == id);
        if let Some(style) = style
            && let Some(mut node) = self.document.sample_of(id)
        {
            for op in edit.ops {
                if let Op::Set { prop, .. } = op {
                    node = node.with(prop);
                }
            }
            if let Some(value) = style.value.kind().value(&node) {
                style.value = value;
            }
        }
        Edit {
            ops: vec![Op::SetStyles(styles)],
            done: edit.done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Document, Fill, Node, Parent, StyleValue, VariableKind};
    use draftnook_doc::{VariableId, VariableValue};

    const RED: Color = Color::hex(0xFF0000);
    const BLUE: Color = Color::hex(0x0000FF);

    fn example() -> (Editor, [NodeId; 2]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 50.0, 50.0);
        let ids = [Color::hex(0), RED].map(|color| {
            let node = Node::rectangle(page, "Card", rect, color);
            document.add_node(node).unwrap()
        });
        (Editor::new(document), ids)
    }

    fn color(editor: &Editor, id: NodeId) -> Color {
        editor.document.node(id).unwrap().fills[0].color().unwrap()
    }

    fn variable(editor: &mut Editor, value: Color) -> VariableId {
        let all = editor.add_collection();
        editor.add_variable(all, VariableKind::Color);
        let all = editor.document.collections()[0].clone();
        let id = all.variables[0].id;
        editor.commit(editor.set_value(id, all.modes[0].id, VariableValue::Color(value)));
        id
    }

    #[test]
    fn layers_follow_a_style_with_a_variable() {
        let (mut editor, [first, second]) = example();
        editor.select(first);
        editor.create_style(StyleKind::Fills, "Card");
        let style = editor.document.styles()[0].id;
        editor.select(second);
        editor.commit(editor.use_style(StyleKind::Fills, Some(style)));
        assert_eq!(color(&editor, second), Color::hex(0));

        let id = variable(&mut editor, BLUE);
        let fills = vec![Fill::solid(editor.variable_color(id).unwrap())];
        let op = Op::Set {
            node: NodeId::default(),
            prop: Prop::Fills(fills),
        };
        let edit = Edit {
            ops: vec![op],
            done: true,
        };
        editor.edit(Some(editor.change_style(style, edit)));
        for id in [first, second] {
            assert_eq!(color(&editor, id).plain(), BLUE);
        }
        let mode = editor.document.collections()[0].modes[0].id;
        editor.commit(editor.set_value(id, mode, VariableValue::Color(RED)));
        assert_eq!(color(&editor, first).plain(), RED);

        // A fill of its own ends the connection, and detaching keeps the look.
        let prop = Prop::Fills(vec![Fill::solid(BLUE)]);
        editor.commit(vec![Op::Set { node: second, prop }]);
        assert!(editor.document.node(second).unwrap().styles.is_empty());
        assert_eq!(color(&editor, second), BLUE);
        editor.select(first);
        editor.commit(editor.use_style(StyleKind::Fills, None));
        assert!(editor.document.node(first).unwrap().styles.is_empty());
        assert_eq!(color(&editor, first).plain(), RED);
        editor.run(Command::Undo);
        assert_eq!(editor.document.node(first).unwrap().styles.len(), 1);
    }

    #[test]
    fn names_of_styles_are_unique() {
        let (mut editor, [first, _]) = example();
        editor.select(first);
        for name in ["Card", " Card", ""] {
            editor.create_style(StyleKind::Fills, name);
        }
        let last = editor.document.styles()[2].id;
        editor.rename_style(last, "Card");
        editor.rename_style(last, "Card 3");
        let styles = editor.document.styles().iter();
        let names: Vec<_> = styles.map(|style| style.name.as_str()).collect();
        assert_eq!(names, ["Card", "Card 2", "Card 3"]);
        assert!(
            matches!(&editor.document.styles()[0].value, StyleValue::Fills(all) if all.len() == 1)
        );
    }
}
