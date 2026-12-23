//! Components, and changes of layers that belong to an instance.

use std::collections::BTreeSet;

use draftnook_doc::{
    Component, Document, Node, NodeId, NodeKind, Op, Page, PageId, Parent, Prop, Sizing,
    TextContent,
};

use crate::Editor;

impl Editor {
    /// Frames become components. Everything else gets a frame first.
    pub(crate) fn create_component(&mut self) {
        let is_plain = |id: &NodeId| {
            let node = self.document.node(*id);
            let is_frame = node.is_some_and(|node| matches!(node.kind, NodeKind::Frame { .. }));
            is_frame && self.document.instance(*id).is_none()
        };
        let is_wrapped = !self.selection.iter().all(is_plain);
        if is_wrapped {
            self.wrap_selection(NodeKind::Frame { clip: false });
        }
        let ops = self.selection.iter().map(|id| Op::Set {
            node: *id,
            prop: Prop::Component(Some(Component::default())),
        });
        self.change(ops.collect(), is_wrapped);
    }

    /// Whether this is a component, an instance or a part of one.
    pub fn is_component(&self, id: NodeId) -> bool {
        let node = self.document.node(id);
        node.is_some_and(|node| node.component.is_some()) || self.document.origin(id).is_some()
    }

    /// Whether this component was deleted while instances still use it.
    pub fn is_removed(&self, component: NodeId) -> bool {
        let place = self.source.place(component);
        place.is_some_and(|(parent, _)| parent == Parent::Page(PageId::REMOVED))
    }

    pub(crate) fn can_create_component(&self) -> bool {
        self.selected_nodes().any(|node| node.component.is_none())
    }

    /// Whether a selected layer is a part of an instance. Its structure comes from the
    /// component and cannot be changed here.
    pub(crate) fn is_structure_fixed(&self) -> bool {
        let mut ids = self.selection.iter();
        ids.any(|id| self.document.is_inside_instance(*id))
    }

    /// Changes of layers inside of an instance become overrides of the instance. `document`
    /// is the source after all operations before this one.
    pub(crate) fn to_source(&self, document: &Document, op: Op) -> Vec<Op> {
        let shows =
            |parent| matches!(parent, Parent::Node(id) if self.document.origin(id).is_some());
        match op {
            Op::Insert { parent, .. } if shows(parent) => vec![],
            Op::Move { node, parent, .. }
                if shows(parent) || self.document.is_inside_instance(node) =>
            {
                vec![]
            }
            Op::Remove { node } if self.document.is_inside_instance(node) => {
                let prop = Prop::Visible(false);
                Vec::from_iter(self.overridden(document, node, prop))
            }
            Op::Remove { node } => removal(document, node),
            Op::Set { node, prop } => {
                let is_whole = matches!(prop, Prop::Kind(NodeKind::Instance(_)));
                let origin = self.document.origin(node);
                match origin {
                    Some(origin) if !is_whole && (!origin.path.is_empty() || !prop.is_own()) => {
                        Vec::from_iter(self.overridden(document, node, prop))
                    }
                    _ => vec![Op::Set { node, prop }],
                }
            }
            op => vec![op],
        }
    }

    fn overridden(&self, document: &Document, id: NodeId, prop: Prop) -> Option<Op> {
        let origin = self.document.origin(id)?;
        let shown = self.document.node(id)?;
        let old = document.node(origin.instance)?;
        let mut new = old.clone();
        for prop in split(shown, prop, origin.path.is_empty()) {
            new.change(&origin.path, prop.clone());
            // What is the same as in the component should follow it again.
            let mut plain = new.clone();
            plain.reset(&origin.path, &prop);
            if document.shown_in(&new, &origin.path) == document.shown_in(&plain, &origin.path) {
                new = plain;
            }
        }
        (new != *old).then_some(Op::Set {
            node: origin.instance,
            prop: Prop::Kind(new.kind),
        })
    }
}

/// Deletes a layer. Components that instances still need move to a page that nobody sees.
fn removal(document: &Document, node: NodeId) -> Vec<Op> {
    let dropped: BTreeSet<_> = document.with_descendants(node).into_iter().collect();
    let needed = document.needed_components(&dropped);
    let mut ops = vec![];
    let parent = Parent::Page(PageId::REMOVED);
    let count = match document.children(parent) {
        Some(children) => children.len(),
        None if needed.is_empty() => 0,
        None => {
            let page = Page::new(PageId::REMOVED, "Removed components");
            let index = document.pages().len();
            ops.push(Op::InsertPage { page, index });
            0
        }
    };
    for (offset, id) in needed.iter().enumerate() {
        let Some(component) = document.node(*id) else {
            continue;
        };
        ops.push(Op::Move {
            node: *id,
            parent,
            index: count + offset,
        });
        // On the page, it stays where it was. This is where it comes back.
        let place = document.to_page(component.parent);
        let place = place * component.transform.to_affine(component.size);
        let transform = component.transform.with_affine(place, component.size);
        ops.push(Op::Set {
            node: *id,
            prop: Prop::Transform(transform),
        });
    }
    if !needed.contains(&node) {
        ops.push(Op::Remove { node });
    }
    ops
}

/// The changes that an instance can store. `is_root` is true for the instance itself.
fn split(shown: &Node, prop: Prop, is_root: bool) -> Vec<Prop> {
    match prop {
        // The text and its look are separate, so that a label of its own still gets the
        // new font of the component.
        Prop::Kind(NodeKind::Text(new)) => {
            let NodeKind::Text(old) = &shown.kind else {
                return vec![];
            };
            let look = |content: &TextContent| TextContent {
                text: String::new(),
                ..content.clone()
            };
            let text = (new.text != old.text).then(|| Prop::Text(new.text.clone()));
            let look = (look(&new) != look(old)).then(|| Prop::Kind(NodeKind::Text(look(&new))));
            text.into_iter().chain(look).collect()
        }
        Prop::Size(new) if is_root && new != shown.size => {
            let mut sizing = shown.sizing;
            if new.width != shown.size.width {
                sizing[0] = Sizing::Fixed;
            }
            if new.height != shown.size.height {
                sizing[1] = Sizing::Fixed;
            }
            vec![Prop::Size(new), Prop::Sizing(sizing)]
        }
        Prop::Size(_) => vec![],
        Prop::Sizing(_) | Prop::Limits(_) if is_root => vec![prop],
        // The place and the name of a layer belong to the component.
        Prop::Transform(_)
        | Prop::Name(_)
        | Prop::Locked(_)
        | Prop::Absolute(_)
        | Prop::Exports(_)
        | Prop::Sizing(_)
        | Prop::Limits(_)
        | Prop::Component(_) => vec![],
        prop => vec![prop],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::{Rect, Size};
    use draftnook_doc::{AutoLayout, Color, Direction, Fill};

    /// A button with a label, and two instances of it.
    fn example() -> (Editor, NodeId, NodeId, [NodeId; 2]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut button = Node::frame(page, "Button", Rect::new(0.0, 0.0, 80.0, 30.0));
        button.layout = Some(AutoLayout {
            padding: [10.0; 4],
            ..AutoLayout::new(Direction::Row)
        });
        button.sizing = [Sizing::Hug; 2];
        let button = document.add_node(button).unwrap();
        let kind = NodeKind::Text(TextContent::new("Label"));
        let label = Node::new(Parent::Node(button), "Label", Rect::ZERO, kind);
        let mut editor = Editor::new(document);
        let label = Op::Insert {
            subtree: draftnook_doc::Subtree::single(editor.source.reserve_id(), label),
            parent: Parent::Node(button),
            index: 0,
        };
        editor.commit(vec![label]);
        let label = editor.document.node(button).unwrap().children[0];
        editor.select(button);
        editor.run(Command::CreateComponent);
        let copies = [(); 2].map(|()| {
            editor.select(button);
            editor.run(Command::Duplicate);
            editor.selection[0]
        });
        (editor, button, label, copies)
    }

    fn set(editor: &mut Editor, node: NodeId, prop: Prop) {
        editor.commit(vec![Op::Set { node, prop }]);
    }

    fn label_with(editor: &Editor, id: NodeId, text: &str, size: f64) -> Prop {
        let content = editor.text(id).unwrap().clone();
        let text = text.to_owned();
        Prop::Kind(NodeKind::Text(TextContent {
            text,
            size,
            ..content
        }))
    }

    #[test]
    fn a_copy_of_a_component_is_an_instance() {
        let (mut editor, button, _, [first, second]) = example();
        for id in [first, second] {
            let instance = editor.source.node(id).unwrap().instance().unwrap();
            assert_eq!(instance.component, button);
            assert!(instance.overrides.is_empty());
        }
        // Creating is one step, also with a new frame.
        let page = Parent::Page(editor.page());
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let node = Node::rectangle(page, "Icon", rect, Color::hex(0));
        let icon = editor.source.add_node(node).unwrap();
        editor.refresh();
        let before = editor.source.clone();
        editor.select(icon);
        editor.run(Command::CreateComponent);
        let component = editor.document.node(editor.selection[0]).unwrap();
        assert!(component.component.is_some());
        assert_eq!(component.children, [icon]);
        assert!(!editor.is_enabled(Command::CreateComponent));
        editor.run(Command::Undo);
        assert_eq!(editor.source.node(icon), before.node(icon));
        assert_eq!(editor.source.pages(), before.pages());
    }

    #[test]
    fn cutting_a_component_moves_it() {
        let (mut editor, button, label, [first, _]) = example();
        editor.select(button);
        let text = editor.copy().unwrap();
        let before = editor.source.clone();
        editor.run(Command::Cut);
        assert!(editor.is_removed(button));
        assert_eq!(editor.document.pages().len(), 1);
        // The instances still show it.
        assert_eq!(editor.document.node(first).unwrap().children.len(), 1);
        editor.run(Command::Undo);
        assert_eq!(editor.source.pages(), before.pages());
        editor.run(Command::Redo);

        editor.add_page();
        editor.paste(&text, crate::PastePlace::Center);
        assert_eq!(editor.selection, [button]);
        assert_eq!(
            editor.document.place(button).unwrap().0,
            Parent::Page(editor.page())
        );
        // Now that it exists, pasting again creates an instance.
        editor.paste(&text, crate::PastePlace::Center);
        let copy = editor.selection[0];
        assert_eq!(editor.document.instance(copy).unwrap().component, button);

        // Another file does not know the component. There, it is a new one.
        let mut other = Editor::new(Document::new());
        other.paste(&text, crate::PastePlace::Center);
        let node = other.source.node(other.selection[0]).unwrap();
        assert!(node.component.is_some());
        editor.show_page(editor.document.pages()[0].id);
        editor.select(first);
        let inner = editor.document.id_inside(first, &[label]);
        let own = label_with(&editor, inner, "Own", 16.0);
        set(&mut editor, inner, own);
        let text = editor.copy().unwrap();
        other.paste(&text, crate::PastePlace::Center);
        let node = other.source.node(other.selection[0]).unwrap();
        assert!(node.instance().is_none() && node.component.is_none());
        assert_eq!(other.text(node.children[0]).unwrap().text, "Own");
    }

    #[test]
    fn a_label_of_its_own_still_follows_the_look() {
        let (mut editor, _, label, [first, second]) = example();
        let [own, other] = [first, second].map(|id| editor.document.id_inside(id, &[label]));
        let text = |editor: &Editor, id| {
            let content = editor.text(id).unwrap();
            (content.text.clone(), content.size)
        };
        let width = |editor: &Editor, id| editor.document.node(id).unwrap().size.width;
        let old_width = width(&editor, first);
        let prop = label_with(&editor, own, "A longer label", 16.0);
        set(&mut editor, own, prop);
        assert_eq!(text(&editor, own), ("A longer label".to_owned(), 16.0));
        // The instance grows with its label.
        assert!(width(&editor, first) > old_width + 20.0);
        assert_eq!(width(&editor, second), old_width);

        let prop = label_with(&editor, label, "New", 20.0);
        set(&mut editor, label, prop);
        assert_eq!(text(&editor, own), ("A longer label".to_owned(), 20.0));
        assert_eq!(text(&editor, other), ("New".to_owned(), 20.0));

        // The same text as in the component is no change any more.
        let prop = label_with(&editor, own, "New", 20.0);
        set(&mut editor, own, prop);
        let instance = editor.document.instance(first).unwrap();
        assert!(instance.overrides.is_empty(), "{instance:?}");
    }

    #[test]
    fn only_the_look_of_inner_layers_can_change() {
        let (mut editor, button, label, [first, second]) = example();
        let inner = editor.document.id_inside(first, &[label]);
        let red = vec![Fill::solid(Color::hex(0xFF0000))];
        set(&mut editor, inner, Prop::Fills(red.clone()));
        set(&mut editor, first, Prop::Opacity(0.5));
        assert_eq!(editor.document.node(inner).unwrap().fills, red);
        assert_eq!(editor.document.node(first).unwrap().opacity, 0.5);
        assert_eq!(editor.document.node(second).unwrap().opacity, 1.0);

        // Renaming and moving the original changes nothing about that.
        let page = Parent::Page(editor.page());
        let extra = Node::rectangle(page, "Icon", Rect::new(0.0, 0.0, 5.0, 5.0), Color::hex(0));
        let extra = editor.source.add_node(extra).unwrap();
        editor.refresh();
        editor.move_layers(&[extra], Parent::Node(button), 0);
        editor.rename(label, "Text");
        let shown = editor.document.node(inner).unwrap();
        assert_eq!((shown.name.as_str(), &shown.fills), ("Text", &red));

        let before = editor.source.clone();
        editor.select(inner);
        for command in [Command::Group, Command::Cut, Command::BringToFront] {
            assert!(!editor.is_enabled(command), "{command:?}");
        }
        editor.rename(inner, "Other");
        editor.nudge((10.0, 0.0).into());
        editor.move_layers(&[inner], page, 0);
        editor.move_layers(&[extra], Parent::Node(first), 0);
        assert_eq!(editor.source, before);
        editor.run(Command::Delete);
        assert!(!editor.document.node(inner).unwrap().visible);
        editor.run(Command::Undo);

        // An instance as a whole can get another size.
        set(&mut editor, first, Prop::Size(Size::new(300.0, 100.0)));
        assert_eq!(
            editor.document.node(first).unwrap().size,
            Size::new(300.0, 100.0)
        );
    }
}
