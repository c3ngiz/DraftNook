//! What the inspector shows about the selected layers, and how it changes them.

use std::borrow::Cow;

use draftnook_doc::{
    BindTarget, Document, Node, NodeId, NodeKind, Op, Prop, StyleKind, TextContent,
};

use crate::Editor;
use crate::layout::group::place;

/// What a control of the inspector wants to change. Only the editor carries it out.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub ops: Vec<Op>,
    /// False while the user still drags. Then the change is shown, but not recorded.
    pub done: bool,
}

impl Edit {
    pub fn finished(ops: Vec<Op>) -> Self {
        Self { ops, done: true }
    }
}

/// The selected layers, for controls that show and change all of them at once.
pub struct Layers<'a> {
    /// Before the current drag. Changes start from here.
    pub(crate) saved: Vec<(NodeId, Cow<'a, Node>)>,
    /// As they are visible now.
    pub(crate) shown: Vec<Cow<'a, Node>>,
    pub(crate) editor: &'a Editor,
    /// Whether this is a style that only looks like a layer.
    pub(crate) is_style: bool,
}

impl Layers<'_> {
    pub fn editor(&self) -> &Editor {
        self.editor
    }

    pub fn is_style(&self) -> bool {
        self.is_style
    }

    /// The first one before the current drag.
    pub fn first_saved(&self) -> Option<&Node> {
        self.saved.first().map(|(_, node)| node.as_ref())
    }

    pub fn count(&self) -> usize {
        self.shown.len()
    }

    /// The first one that was selected.
    pub fn first(&self) -> Option<&Node> {
        self.shown.first().map(Cow::as_ref)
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

    /// Gives all layers this property.
    pub fn set(&self, prop: Prop) -> Edit {
        Edit::finished(self.change(|_| vec![prop.clone()]))
    }

    /// One operation for each new property that `change` returns. For groups, a new
    /// size means one for every layer inside.
    pub fn change(&self, change: impl Fn(&Node) -> Vec<Prop>) -> Vec<Op> {
        let mut ops = vec![];
        for (id, node) in &self.saved {
            let (mut transform, mut size) = (node.transform, node.size);
            for prop in change(node) {
                match prop {
                    Prop::Transform(new) if node.kind.is_group() => transform = new,
                    Prop::Size(new) if node.kind.is_group() => size = new,
                    prop => ops.push(Op::Set { node: *id, prop }),
                }
            }
            if (transform, size) != (node.transform, node.size) {
                ops.extend(place(&self.editor.document, *id, transform, size));
            }
        }
        ops
    }
}

impl Editor {
    /// Keeps the look of the first selected layer for `paste_properties`.
    pub(crate) fn copy_properties(&mut self) {
        self.copied_look = self.layers().first().cloned();
    }

    pub(crate) fn paste_properties(&mut self) {
        if let Some(source) = &self.copied_look {
            self.commit(self.layers().change(|node| look(source, node)));
        }
    }

    /// The document as it is visible now, including a change that is not finished.
    pub fn shown(&self) -> &Document {
        self.preview.as_ref().unwrap_or(&self.document)
    }

    pub fn layers(&self) -> Layers<'_> {
        let nodes = self.selection.iter();
        let saved = nodes.filter_map(|id| Some((*id, self.document.measured(*id)?)));
        let shown = self.shown();
        Layers {
            saved: saved.collect(),
            shown: self
                .selection
                .iter()
                .filter_map(|id| shown.measured(*id))
                .collect(),
            editor: self,
            is_style: false,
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

/// The properties of `source` that suit another layer.
fn look(source: &Node, target: &Node) -> Vec<Prop> {
    let mut props = vec![
        Prop::Opacity(source.opacity),
        Prop::Effects(source.effects.clone()),
    ];
    if source.kind == NodeKind::Group || target.kind == NodeKind::Group {
        return props;
    }
    props.push(Prop::Strokes(source.strokes.clone()));
    let is_line = |node: &Node| matches!(node.kind, NodeKind::Line { .. });
    if !is_line(source) && !is_line(target) {
        props.push(Prop::Fills(source.fills.clone()));
    }
    if source.is_frame() && target.is_frame() {
        props.push(Prop::Guides(source.guides.clone()));
    }
    if source.has_corners() && target.has_corners() {
        props.push(Prop::CornerRadii(source.corner_radii));
        props.push(Prop::CornerSmoothing(source.corner_smoothing));
    }
    if let (NodeKind::Text(from), NodeKind::Text(to)) = (&source.kind, &target.kind) {
        let content = TextContent {
            text: to.text.clone(),
            sizing: to.sizing,
            ..from.clone()
        };
        props.push(Prop::Kind(NodeKind::Text(content)));
    }
    let bindings = [
        BindTarget::Opacity,
        BindTarget::StrokeWidth,
        BindTarget::FontSize,
    ];
    for part in bindings.into_iter().chain(BindTarget::RADII) {
        if let Some(id) = source.bindings.get(&part)
            && part.value(target).is_some()
        {
            props.push(Prop::Binding(part, Some(*id)));
        }
    }
    for (kind, style) in &source.styles {
        let is_wrong = *kind == StyleKind::Fills && is_line(target);
        if kind.value(target).is_some() && !is_wrong {
            props.push(Prop::Style(*kind, Some(*style)));
        }
    }
    props
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Fill, Parent, sample};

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
    fn pasted_properties_suit_the_target() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 50.0, 50.0);
        let mut source = Node::rectangle(page, "Rectangle", rect, Color::hex(0xFF0000));
        source.corner_radii = [8.0; 4];
        source.opacity = 0.5;
        let mut text = |text: &str, size| {
            let content = TextContent {
                size,
                ..TextContent::new(text)
            };
            let node = Node::new(page, "Text", rect, NodeKind::Text(content));
            document.add_node(node).unwrap()
        };
        let (small, large) = (text("small", 10.0), text("large", 40.0));
        let source = document.add_node(source).unwrap();
        let mut editor = Editor::new(document);
        editor.select(source);
        editor.run(Command::CopyProperties);
        editor.select(small);
        editor.run(Command::PasteProperties);
        let node = editor.document.node(small).unwrap();
        assert_eq!(node.fills, [Fill::solid(Color::hex(0xFF0000))]);
        assert_eq!((node.opacity, node.corner_radii), (0.5, [0.0; 4]));

        editor.select(large);
        editor.run(Command::CopyProperties);
        editor.select(small);
        editor.run(Command::PasteProperties);
        let content = editor.text(small).unwrap();
        assert_eq!((content.text.as_str(), content.size), ("small", 40.0));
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
