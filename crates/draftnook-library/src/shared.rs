//! Shared libraries: published states of files, in the folder `.libraries`.

use std::io;
use std::path::{Path, PathBuf};

use draftnook_doc::{Document, FileId, Item, Library};
use draftnook_file::{FileError, library_info, open_library, save_library};
use sha2::{Digest, Sha256};

const FOLDER: &str = ".libraries";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    New,
    Changed,
    Removed,
}

fn path(folder: &Path, id: FileId) -> PathBuf {
    folder.join(FOLDER).join(format!("{id}.dnklib"))
}

fn hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What the file would publish now. `previous` is what it has published last.
pub fn snapshot(
    document: &Document,
    id: FileId,
    name: &str,
    previous: Option<&Library>,
) -> Result<Library, FileError> {
    let shared = document.with_shared_ids(id);
    let names = document.own_items().into_iter();
    let items = names.map(|(old, kind, name)| {
        let id = id.item(old);
        let json = serde_json::to_vec(&shared.item(id)).map_err(io::Error::from)?;
        Ok(Item {
            id,
            kind,
            name: name.to_owned(),
            hash: hash(&json),
        })
    });
    let items = items.collect::<Result<_, FileError>>()?;
    Ok(Library {
        id,
        name: name.to_owned(),
        version: previous.map_or(1, |library| library.version + 1),
        items,
        document: shared,
    })
}

/// What another state of a library has changed, the removed items last.
pub fn differences<'a>(old: Option<&'a Library>, new: &'a Library) -> Vec<(Change, &'a Item)> {
    let old = old.map_or(&[][..], |library| &library.items);
    let same = |items: &'a [Item], item: &Item| items.iter().find(|other| other.id == item.id);
    let changed = new.items.iter().filter_map(|item| match same(old, item) {
        None => Some((Change::New, item)),
        Some(old) => (old.hash != item.hash).then_some((Change::Changed, item)),
    });
    let removed = old.iter().filter(|item| same(&new.items, item).is_none());
    changed
        .chain(removed.map(|item| (Change::Removed, item)))
        .collect()
}

/// The last published state. `None` if there is none.
pub fn load(folder: &Path, id: FileId) -> Result<Option<Library>, FileError> {
    match open_library(&path(folder, id)) {
        Ok(library) if library.id == id => Ok(Some(library)),
        Ok(_) => Err(FileError::Damaged("it is another library".to_owned())),
        Err(FileError::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// All published libraries, sorted by name and without their documents. A damaged one is
/// left out, so that it does not hide the others.
pub fn available(folder: &Path) -> Vec<Library> {
    let files = std::fs::read_dir(folder.join(FOLDER)).into_iter().flatten();
    let paths = files.filter_map(|file| Some(file.ok()?.path()));
    let paths = paths.filter(|path| path.extension().is_some_and(|ending| ending == "dnklib"));
    let mut libraries: Vec<_> = paths.filter_map(|path| library_info(&path).ok()).collect();
    libraries.sort_by_key(|library| library.name.to_lowercase());
    libraries
}

/// Replaces the last published state.
pub fn publish(folder: &Path, library: &Library) -> Result<(), FileError> {
    std::fs::create_dir_all(folder.join(FOLDER))?;
    save_library(library, &path(folder, library.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{
        Color, Component, Instance, ItemKind, Node, NodeId, NodeKind, Op, Parent, Prop, Style,
        StyleValue,
    };

    /// A component on a page, and a style.
    fn design() -> (Document, NodeId) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut button = Node::frame(page, "Button", Rect::new(5.0, 5.0, 100.0, 40.0));
        button.component = Some(Component::default());
        let button = document.add_node(button).unwrap();
        let kind = NodeKind::Instance(Instance::new(button));
        let rect = Rect::new(200.0, 0.0, 300.0, 40.0);
        let instance = Node::shape(page, "Use", rect, Color::hex(0), kind);
        document.add_node(instance).unwrap();
        let style = Style {
            id: document.reserve_style_id(),
            name: "Card".to_owned(),
            value: StyleValue::Effects(vec![]),
        };
        document.apply(Op::SetStyles(vec![style])).unwrap();
        (document, button)
    }

    #[test]
    fn publishing_again_finds_only_what_has_changed() {
        let folder = Folder::new("publish");
        let (mut document, button) = design();
        let id = document.file_id();
        assert!(load(&folder.path, id).unwrap().is_none());
        let first = snapshot(&document, id, "Design", None).unwrap();
        let kinds: Vec<_> = first.items.iter().map(|item| item.kind).collect();
        assert_eq!(kinds, [ItemKind::Component, ItemKind::Style]);
        assert_eq!(differences(None, &first).len(), 2);
        publish(&folder.path, &first).unwrap();

        // Nothing has changed, also not after moving the component to another place.
        let old = load(&folder.path, id).unwrap().unwrap();
        folder.write(".libraries/damaged.dnklib");
        let names = available(&folder.path)
            .into_iter()
            .map(|library| library.name);
        assert_eq!(names.collect::<Vec<_>>(), ["Design"]);
        assert_eq!(old.items, first.items);
        assert_eq!(old.document.nodes().count(), 2);
        let set = |document: &mut Document, prop| {
            document.apply(Op::Set { node: button, prop }).unwrap();
        };
        let mut transform = document.node(button).unwrap().transform;
        transform.position.x += 50.0;
        set(&mut document, Prop::Transform(transform));
        let same = snapshot(&document, id, "Design", Some(&old)).unwrap();
        assert_eq!(differences(Some(&old), &same), []);

        set(&mut document, Prop::Name("Big button".to_owned()));
        document.apply(Op::SetStyles(vec![])).unwrap();
        let new = snapshot(&document, id, "Design", Some(&old)).unwrap();
        assert_eq!(new.version, 2);
        let found = differences(Some(&old), &new).into_iter();
        let found: Vec<_> = found.map(|(change, item)| (change, &*item.name)).collect();
        let expected = [(Change::Changed, "Big button"), (Change::Removed, "Card")];
        assert_eq!(found, expected);
    }
}
