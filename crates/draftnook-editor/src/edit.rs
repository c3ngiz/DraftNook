use draftnook_doc::{Document, Node, NodeId, Op, Prop};

use crate::Editor;

/// What a control of the inspector wants to change. Only the editor carries it out.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub ops: Vec<Op>,
    /// False while the user still drags. Then the change is shown, but not recorded.
    pub done: bool,
}

/// The selected layers, for controls that show and change all of them at once.
pub struct Layers<'a> {
    /// Before the current drag. Changes start from here.
    saved: Vec<(NodeId, &'a Node)>,
    /// As they are visible now.
    shown: Vec<&'a Node>,
}

impl<'a> Layers<'a> {
    pub fn count(&self) -> usize {
        self.shown.len()
    }

    /// The first one that was selected.
    pub fn first(&self) -> Option<&'a Node> {
        self.shown.first().copied()
    }

    /// The value that all layers share, or `None` if they differ.
    pub fn common<T: PartialEq>(&self, get: impl Fn(&Node) -> T) -> Option<T> {
        let mut values = self.shown.iter().map(|node| get(node));
        let first = values.next()?;
        values.all(|value| value == first).then_some(first)
    }

    pub fn all(&self, test: impl Fn(&Node) -> bool) -> bool {
        self.shown.iter().all(|node| test(node))
    }

    /// One operation for each new property that `change` returns.
    pub fn change(&self, change: impl Fn(&Node) -> Vec<Prop>) -> Vec<Op> {
        let ops = self.saved.iter().flat_map(|(id, node)| {
            let props = change(node).into_iter();
            props.map(|prop| Op::Set { node: *id, prop })
        });
        ops.collect()
    }
}

impl Editor {
    /// The document as it is visible now, including a change that is not finished.
    pub fn shown(&self) -> &Document {
        self.preview.as_ref().unwrap_or(&self.document)
    }

    pub fn layers(&self) -> Layers<'_> {
        let nodes = self.selection.iter();
        let saved = nodes.filter_map(|id| Some((*id, self.document.node(*id)?)));
        let shown = self.shown();
        Layers {
            saved: saved.collect(),
            shown: self
                .selection
                .iter()
                .filter_map(|id| shown.node(*id))
                .collect(),
        }
    }

    /// The app calls this for every frame with what the inspector returned.
    pub fn edit(&mut self, edit: Option<Edit>) {
        match edit {
            // During a gesture, the document must not change under it.
            Some(_) if self.is_dragging() => {}
            Some(Edit { ops, done: true }) => {
                self.is_editing = false;
                self.commit(ops);
            }
            Some(Edit { ops, done: false }) => {
                self.is_editing = true;
                self.preview(ops);
            }
            // The control disappeared during a drag, for example with Esc.
            None if self.is_editing => {
                self.is_editing = false;
                self.refresh();
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::sample;

    fn names(editor: &Editor) -> Option<String> {
        editor.layers().common(|node| node.name.clone())
    }

    fn rename_all(editor: &Editor, done: bool) -> Option<Edit> {
        let ops = editor
            .layers()
            .change(|node| vec![Prop::Name(format!("{}!", node.name))]);
        Some(Edit { ops, done })
    }

    #[test]
    fn several_layers_change_in_one_step() {
        let mut editor = Editor::new(sample::cards(10));
        let ids = editor.document().pages()[0].children.clone();
        // The first layers of two cards have the same name.
        editor.select(ids[0]);
        editor.toggle(ids[5]);
        assert_eq!(names(&editor), Some("Card".to_owned()));
        editor.edit(rename_all(&editor, true));
        assert_eq!(names(&editor), Some("Card!".to_owned()));
        editor.run(Command::Undo);
        assert_eq!(names(&editor), Some("Card".to_owned()));
        editor.toggle(ids[1]);
        assert_eq!(names(&editor), None);
        editor.toggle(ids[1]);
        assert_eq!(editor.selection(), [ids[0], ids[5]]);
    }

    #[test]
    fn a_preview_is_shown_and_always_starts_from_the_document() {
        let mut editor = Editor::new(sample::cards(5));
        editor.selection = vec![editor.document().pages()[0].children[0]];
        for _ in 0..3 {
            editor.edit(rename_all(&editor, false));
            assert_eq!(names(&editor), Some("Card!".to_owned()));
        }
        assert_eq!(editor.position(), 0);
        editor.edit(None);
        assert_eq!(names(&editor), Some("Card".to_owned()));
    }
}
