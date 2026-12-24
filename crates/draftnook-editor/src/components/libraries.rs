//! Items of shared libraries. Whatever a change uses is copied into the document with it.

use std::borrow::Cow;

use draftnook_doc::{
    Collection, Document, EnabledLibrary, FileId, Library, NodeId, Op, OpError, Prop, Style,
    StyleKind,
};
use draftnook_scene::laid_out;

use crate::Editor;

/// A library that is enabled for the document and was found.
pub struct LoadedLibrary {
    library: Library,
    /// See `Editor::document`.
    shown: Document,
}

impl LoadedLibrary {
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// With the results of auto layout, for previews.
    pub fn document(&self) -> &Document {
        &self.shown
    }
}

impl Editor {
    /// The enabled libraries, if they were not loaded yet. Undo can change them as well.
    pub fn libraries_to_load(&self) -> Option<Vec<FileId>> {
        let enabled = self.source.libraries().enabled.iter();
        let enabled: Vec<_> = enabled.map(|library| library.id).collect();
        (enabled != self.asked_libraries).then_some(enabled)
    }

    /// Call this with what was found of `libraries_to_load`.
    pub fn set_libraries(&mut self, libraries: Vec<Library>) {
        let load = |library: Library| {
            // Images are stored once, and only those that something uses are saved.
            self.source.add_assets_of(&library.document);
            LoadedLibrary {
                shown: laid_out(&library.document, &self.fonts),
                library,
            }
        };
        self.libraries = libraries.into_iter().map(load).collect();
        let enabled = self.source.libraries().enabled.iter();
        self.asked_libraries = enabled.map(|library| library.id).collect();
        // Previews are renewed together with the scene.
        self.refresh();
    }

    pub fn enable_library(&mut self, library: &Library) {
        let mut libraries = self.source.libraries().clone();
        libraries.enabled.push(EnabledLibrary {
            id: library.id,
            name: library.name.clone(),
            reviewed: library.version,
        });
        self.commit(vec![Op::SetLibraries(libraries)]);
    }

    /// What the file uses from it stays.
    pub fn disable_library(&mut self, id: FileId) {
        let mut libraries = self.source.libraries().clone();
        libraries.enabled.retain(|library| library.id != id);
        self.commit(vec![Op::SetLibraries(libraries)]);
    }

    /// The components of all enabled libraries, each with the name of its library and the
    /// document that shows it. Of a missing library, these are the copied ones.
    pub fn library_components(&self) -> Vec<(&str, &Document, Vec<NodeId>)> {
        let enabled = self.source.libraries().enabled.iter();
        let components = enabled.map(|library| {
            let mut loaded = self.libraries.iter();
            let found = loaded.find(|loaded| loaded.library.id == library.id);
            let (document, ids) = match found {
                Some(found) => {
                    let all = found.shown.components().map(|(_, id)| id);
                    let is_first = |id: &NodeId| found.shown.default_variant(*id) == *id;
                    (&found.shown, all.filter(is_first).collect())
                }
                None => {
                    let ids = self.source.copied_components(library.id);
                    (&self.document, ids)
                }
            };
            (library.name.as_str(), document, ids)
        });
        components.collect()
    }

    /// The variables to choose from: those of the file, then those of its libraries with
    /// their names. A copied collection is only listed once.
    pub fn offered_collections(&self) -> Vec<(Option<&str>, &Collection)> {
        let library_of = |id| {
            self.library_name(|document| document.collections().iter().any(|all| all.id == id))
        };
        let own = self.document.collections();
        let others = self
            .libraries
            .iter()
            .flat_map(|loaded| loaded.shown.collections());
        let others = others.filter(|other| own.iter().all(|all| all.id != other.id));
        let all = own.iter().chain(others);
        all.map(|all| (library_of(all.id).filter(|_| all.id.is_shared()), all))
            .collect()
    }

    /// The same for styles.
    pub fn offered_styles(&self, kind: StyleKind) -> Vec<(Option<&str>, &Style)> {
        let library_of = |id| self.library_name(|document| document.style(id).is_some());
        let own = self.document.styles();
        let others = self
            .libraries
            .iter()
            .flat_map(|loaded| loaded.shown.styles());
        let others = others.filter(|other| own.iter().all(|all| all.id != other.id));
        let all = own
            .iter()
            .chain(others)
            .filter(|all| all.value.kind() == kind);
        let mut all: Vec<_> = all
            .map(|all| (library_of(all.id).filter(|_| all.id.is_shared()), all))
            .collect();
        // Copied styles belong to the others of their library.
        all.sort_by_key(|(library, _)| *library);
        all
    }

    /// The library that this component comes from.
    pub fn library_of(&self, component: NodeId) -> Option<&str> {
        self.library_name(|document| document.node(component).is_some())
            .filter(|_| component.is_shared())
    }

    fn library_name(&self, contains: impl Fn(&Document) -> bool) -> Option<&str> {
        let mut loaded = self.libraries.iter();
        let found = loaded.find(|loaded| contains(&loaded.shown))?;
        Some(&found.library.name)
    }

    pub(crate) fn lay_out_libraries(&mut self) {
        for loaded in &mut self.libraries {
            loaded.shown = laid_out(&loaded.library.document, &self.fonts);
        }
    }

    pub fn libraries(&self) -> &[LoadedLibrary] {
        &self.libraries
    }

    /// The document that contains this component. If it was copied already, that is the
    /// open one, because then a new instance shows the copy.
    pub fn document_with(&self, component: NodeId) -> &Document {
        let mut others = self.libraries.iter().map(|loaded| &loaded.shown);
        match self.document.node(component) {
            Some(_) => &self.document,
            None => others
                .find(|document| document.node(component).is_some())
                .unwrap_or(&self.document),
        }
    }

    /// The operations that copy what these ones need.
    pub(crate) fn copies_for(&self, ops: &[Op]) -> Vec<Op> {
        if self.libraries.is_empty() {
            return vec![];
        }
        let libraries = self.libraries.iter().map(|loaded| &loaded.library);
        self.source.copies_for(&libraries.collect::<Vec<_>>(), ops)
    }

    /// The source as it is once an instance shows this component.
    pub(crate) fn source_with(&self, component: NodeId) -> Cow<'_, Document> {
        let show = Op::Set {
            node: component,
            prop: Prop::Swap(component),
        };
        let copies = self.copies_for(&[show]);
        if copies.is_empty() {
            return Cow::Borrowed(&self.source);
        }
        let mut document = self.source.clone();
        let is_copied = copies.into_iter().all(|op| document.apply(op).is_ok());
        debug_assert!(is_copied, "a published item cannot be copied");
        Cow::Owned(document)
    }

    /// Copied items are read-only. Otherwise, the next update would undo the change.
    pub(crate) fn check_shared(&self, ops: &[Op]) -> Result<(), OpError> {
        let is_same = |op: &Op| match op {
            Op::Set { node, .. } | Op::Move { node, .. } | Op::Remove { node } => !node.is_shared(),
            Op::SetCollections(new) => {
                let mut old = self.source.collections().iter();
                old.all(|old| !old.id.is_shared() || new.contains(old))
            }
            Op::SetStyles(new) => {
                let mut old = self.source.styles().iter();
                old.all(|old| !old.id.is_shared() || new.contains(old))
            }
            _ => true,
        };
        match ops.iter().all(is_same) {
            true => Ok(()),
            false => Err(OpError::FromLibrary),
        }
    }
}

/// A new list of styles or variables does not know yet what was just copied.
pub(crate) fn with_shared(document: &Document, op: Op) -> Op {
    match op {
        Op::SetCollections(mut new) => {
            let copied = document.collections().iter();
            let copied = copied.filter(|all| all.id.is_shared());
            let missing = copied.filter(|copy| new.iter().all(|all| all.id != copy.id));
            let missing: Vec<_> = missing.cloned().collect();
            new.extend(missing);
            Op::SetCollections(new)
        }
        Op::SetStyles(mut new) => {
            let copied = document.styles().iter();
            let copied = copied.filter(|all| all.id.is_shared());
            let missing = copied.filter(|copy| new.iter().all(|all| all.id != copy.id));
            let missing: Vec<_> = missing.cloned().collect();
            new.extend(missing);
            Op::SetStyles(new)
        }
        op => op,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{
        BindTarget, Color, Component, Fill, Item, Node, NodeKind, Parent, StyleId, TextContent,
        VariableId, VariableKind,
    };

    const RECT: Rect = Rect::new(0.0, 0.0, 60.0, 30.0);
    const RED: Color = Color::hex(0xFF0000);

    pub struct Example {
        pub library: Library,
        /// Both have a text with the name "Label".
        pub small: NodeId,
        pub large: NodeId,
        pub colors: Collection,
        pub style: StyleId,
    }

    pub fn example() -> Example {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        for name in ["Small", "Large"] {
            let mut node = Node::frame(page, name, RECT);
            node.component = Some(Component::default());
            let node = Parent::Node(document.add_node(node).unwrap());
            let kind = NodeKind::Text(TextContent::new(name));
            let label = Node::shape(node, "Label", RECT, RED, kind);
            document.add_node(label).unwrap();
        }
        let mut editor = Editor::new(document);
        let colors = editor.add_collection();
        for kind in [VariableKind::Color, VariableKind::Number] {
            editor.add_variable(colors, kind);
        }
        editor.selection = vec![editor.source.components().next().unwrap().1];
        editor.create_style(StyleKind::Fills, "Card");
        let file = editor.file_id();
        let items = editor.source.own_items().into_iter();
        let items = items.map(|(id, kind, name)| Item {
            id: file.item(id),
            kind,
            name: name.to_owned(),
            hash: "1".to_owned(),
        });
        let document = editor.source.with_shared_ids(file);
        let components: Vec<_> = document.components().map(|(_, id)| id).collect();
        Example {
            small: components[0],
            large: components[1],
            colors: document.collections()[0].clone(),
            style: document.styles()[0].id,
            library: Library {
                id: file,
                name: "Design".to_owned(),
                version: 1,
                items: items.collect(),
                document,
            },
        }
    }

    fn user(example: &Example) -> Editor {
        let mut editor = Editor::new(Document::new());
        editor.set_libraries(vec![example.library.clone()]);
        editor
    }

    #[test]
    fn using_a_component_copies_it_in_the_same_step() {
        let example = example();
        let mut editor = user(&example);
        editor.place_component(example.small, None);
        let instance = editor.selection[0];
        assert_eq!(
            editor.document.instance(instance).unwrap().component,
            example.small
        );
        assert_eq!(editor.document.node(instance).unwrap().size, RECT.size());
        assert!(editor.source.node(example.small).is_some());
        assert!(editor.source.node(example.large).is_none());
        assert!(!editor.is_removed(example.small));
        assert!(!editor.is_enabled(Command::GoToComponent));
        assert!(!editor.is_enabled(Command::RestoreComponent));

        // A change of the text stays when the instance shows the other component.
        let label = editor.document.node(instance).unwrap().children[0];
        let prop = Prop::Text("Hello".to_owned());
        editor.commit(vec![Op::Set { node: label, prop }]);
        editor.swap_component(example.large);
        let shown = editor.document.node(instance).unwrap();
        let text = &editor.document.node(shown.children[0]).unwrap().kind;
        assert!(matches!(text, NodeKind::Text(text) if text.text == "Hello"));
        assert!(editor.source.node(example.large).is_some());

        for _ in 0..3 {
            editor.run(Command::Undo);
        }
        assert_eq!(editor.source.nodes().count(), 0);
    }

    #[test]
    fn copied_items_are_read_only() {
        let example = example();
        let brand = example.colors.variables[0].id;
        let mut editor = user(&example);
        let page = Parent::Page(editor.page);
        let node = Node::rectangle(page, "Card", RECT, Color::hex(0));
        let node = editor.source.add_node(node).unwrap();
        editor.refresh();
        editor.select(node);
        let linked = Fill::solid(Color {
            variable: Some(brand),
            ..RED
        });
        let prop = Prop::Fills(vec![linked]);
        editor.commit(vec![Op::Set { node, prop }]);
        assert!(editor.source.collections().contains(&example.colors));
        editor.commit(editor.use_style(StyleKind::Fills, Some(example.style)));
        assert_eq!(editor.source.styles().len(), 1);

        // Own variables can be added next to them, and can point to them.
        editor.add_collection();
        let own = editor.source.collections()[1].id;
        assert!(!own.is_shared());
        editor.rename_collection(example.colors.id, "Other");
        editor.delete_all(&[crate::Deletion::Style(example.style)]);
        let (node, prop) = (example.small, Prop::Name("Other".to_owned()));
        assert_eq!(
            editor.try_commit(vec![Op::Set { node, prop }]),
            Err(OpError::FromLibrary)
        );
        assert_eq!(editor.source.collections()[0], example.colors);
        assert_eq!(editor.source.styles().len(), 1);
        assert_eq!(editor.source.validate(), Ok(()));
    }

    #[test]
    fn binding_a_property_brings_the_variable() {
        let example = example();
        let gap: VariableId = example.colors.variables[1].id;
        let mut editor = user(&example);
        let page = Parent::Page(editor.page);
        let node = editor.source.add_node(Node::frame(page, "Frame", RECT));
        editor.refresh();
        editor.select(node.unwrap());
        editor.commit(editor.bind(&[BindTarget::PaddingTop], Some(gap)));
        editor.commit(editor.bind(&[BindTarget::Width], Some(gap)));
        assert_eq!(editor.source.collections().len(), 1);
        // Without the library, the file still knows everything.
        editor.set_libraries(vec![]);
        assert!(editor.document.variable(gap).is_some());
    }

    #[test]
    fn a_missing_library_leaves_what_was_copied() {
        let example = example();
        let mut editor = Editor::new(Document::new());
        editor.enable_library(&example.library);
        assert_eq!(editor.libraries_to_load(), Some(vec![example.library.id]));
        editor.set_libraries(vec![example.library.clone()]);
        assert_eq!(editor.libraries_to_load(), None);
        let offered = |editor: &Editor| {
            let mut all = editor.library_components();
            let (name, _, components) = all.pop().unwrap();
            assert_eq!(name, "Design");
            components
        };
        assert_eq!(offered(&editor), [example.small, example.large]);
        let [(library, _)] = editor.offered_collections()[..] else {
            panic!("there is one collection");
        };
        assert_eq!(library, Some("Design"));
        editor.place_component(example.small, None);

        // Now the library is gone.
        editor.set_libraries(vec![]);
        assert_eq!(editor.libraries_to_load(), None);
        assert_eq!(offered(&editor), [example.small]);
        editor.place_component(example.small, None);
        assert_eq!(editor.scene().items.len(), 4);
        for _ in 0..3 {
            editor.run(Command::Undo);
        }
        assert_eq!(editor.libraries_to_load(), Some(vec![]));
    }
}
