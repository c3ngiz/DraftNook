//! New versions of library items that the document uses.

use draftnook_doc::{FileId, ItemId, ItemKind, Library, Op, OpError};

use crate::Editor;

/// A copied item that is different in the library now.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub id: ItemId,
    pub library: FileId,
    pub kind: ItemKind,
    /// Of the copy in this file.
    pub name: String,
    /// `None` if the library does not have it any more. Then the file keeps its copy.
    pub new_name: Option<String>,
}

impl Editor {
    /// What has changed since somebody decided about the updates the last time.
    pub fn updates(&self) -> Vec<Update> {
        let news = self.unreviewed();
        if news.is_empty() {
            return vec![];
        }
        let mut used = self.source.clone();
        used.remove_unused_items();
        let copies = used.libraries().copies.iter();
        let updates = copies.filter_map(|(id, copy)| {
            let library = news.iter().find(|library| library.id == copy.library)?;
            let new = library.items.iter().find(|item| item.id == *id);
            if new.is_some_and(|item| item.hash == copy.hash) {
                return None;
            }
            let (kind, name) = used.item(*id)?.describe();
            Some(Update {
                id: *id,
                library: copy.library,
                kind,
                name,
                new_name: new.map(|item| item.name.clone()),
            })
        });
        updates.collect()
    }

    fn unreviewed(&self) -> Vec<&Library> {
        let enabled = &self.source.libraries().enabled;
        let libraries = self.libraries.iter().map(|loaded| loaded.library());
        let is_new = |library: &&Library| {
            let mut enabled = enabled.iter().filter(|other| other.id == library.id);
            enabled.any(|enabled| enabled.reviewed < library.version)
        };
        libraries.filter(is_new).collect()
    }

    /// Takes over these items, in one undo step. The other updates are offered again after
    /// the next publishing. An error means that the new state does not fit together.
    pub fn accept_updates(&mut self, accepted: &[ItemId]) -> Result<(), OpError> {
        let news = self.unreviewed();
        let items = accepted.iter().filter_map(|id| {
            let mut libraries = news.iter();
            let library = libraries.find(|all| all.items.iter().any(|item| item.id == *id))?;
            Some((*id, library.document.item(*id)?, library.copy(*id)))
        });
        let mut ops = self.source.take_items(items.collect());
        let mut document = self.source.clone();
        for op in &ops {
            document.apply(op.clone())?;
        }
        // The new items can use others that the file does not have yet.
        let libraries: Vec<_> = self.libraries.iter().map(|all| all.library()).collect();
        let more = document.missing_copies(&libraries);
        for op in &more {
            document.apply(op.clone())?;
        }
        ops.extend(more);
        let mut known = document.libraries().clone();
        for enabled in &mut known.enabled {
            if let Some(library) = news.iter().find(|library| library.id == enabled.id) {
                enabled.reviewed = library.version;
            }
        }
        ops.push(Op::SetLibraries(known));
        let (settled, ops) = self.settle_after(ops, vec![])?;
        settled.validate()?;
        self.source.reserve_ids_of(&settled);
        let result = self.history.commit(&mut self.source, ops);
        self.refresh();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use crate::components::libraries::tests::example;
    use draftnook_doc::{Document, NodeId, NodeKind, Prop};

    /// The next version of the library. Items that are not in the list have changed.
    fn next(old: &Library, same: &[&str], change: impl FnOnce(&mut Document)) -> Library {
        let mut new = old.clone();
        new.version += 1;
        change(&mut new.document);
        new.items
            .retain(|item| new.document.item(item.id).is_some());
        for item in &mut new.items {
            let (_, name) = new.document.item(item.id).unwrap().describe();
            if !same.contains(&name.as_str()) {
                item.hash.push('+');
            }
            item.name = name;
        }
        new
    }

    fn rename(document: &mut Document, node: NodeId, name: &str) {
        let prop = Prop::Name(name.to_owned());
        document.apply(Op::Set { node, prop }).unwrap();
    }

    #[test]
    fn updates_are_offered_until_somebody_decides() {
        let example = example();
        let first = example.library;
        let mut editor = Editor::new(Document::new());
        editor.enable_library(&first);
        editor.set_libraries(vec![first.clone()]);
        for component in [example.small, example.large] {
            editor.place_component(component, None);
        }
        assert_eq!(editor.updates(), []);
        let instance = editor.selection()[0];
        let label = editor.document.node(instance).unwrap().children[0];
        let prop = Prop::Text("Own".to_owned());
        editor.commit(vec![Op::Set { node: label, prop }]);
        let text = |editor: &Editor, index: usize| {
            let node = editor.document.node(instance).unwrap();
            match &editor.document.node(node.children[index]).unwrap().kind {
                NodeKind::Text(content) => content.text.clone(),
                kind => panic!("{kind:?}"),
            }
        };

        // One component is gone, and the other one has another name and one more text.
        let second = next(&first, &["Collection 1", "Card"], |document| {
            let node = example.small;
            document.apply(Op::Remove { node }).unwrap();
            rename(document, example.large, "Big");
            let label = document.node(example.large).unwrap().children[0];
            let mut more = document.node(label).unwrap().clone();
            more.kind = NodeKind::Text(draftnook_doc::TextContent::new("More"));
            document.add_node(more).unwrap();
        });
        // The new layer got a number of this document instead of one for all files.
        let second = Library {
            document: second.document.with_shared_ids(first.id),
            ..second
        };
        editor.set_libraries(vec![second.clone()]);
        let mut updates = editor.updates();
        updates.sort_by_key(|update| update.new_name.is_some());
        let names: Vec<_> = updates
            .iter()
            .map(|update| (update.name.as_str(), update.new_name.as_deref()))
            .collect();
        assert_eq!(names, [("Small", None), ("Large", Some("Big"))]);

        // Accepting is one step, and the change of the instance stays.
        let before = editor.source.clone();
        editor.accept_updates(&[updates[1].id]).unwrap();
        assert_eq!(editor.updates(), []);
        assert_eq!(
            (text(&editor, 0), text(&editor, 1)),
            ("Own".into(), "More".into())
        );
        assert!(editor.source.node(example.small).is_some());
        editor.run(Command::Undo);
        assert_eq!(editor.source.pages(), before.pages());
        assert_eq!(editor.source.libraries(), before.libraries());

        // What was declined comes back with the next version only.
        editor.accept_updates(&[]).unwrap();
        assert_eq!(editor.updates(), []);
        assert_eq!(editor.source.node(example.large).unwrap().name, "Large");
        let third = next(&second, &["Big", "Collection 1", "Card"], |_| {});
        editor.set_libraries(vec![third]);
        assert_eq!(editor.updates().len(), 2);
    }
}
