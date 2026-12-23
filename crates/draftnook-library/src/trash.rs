//! Deleted designs wait in `.trash` until you empty it. Each one has a folder of its own
//! with a note that says where it belongs, so equal names never meet.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use draftnook_file::save_json;
use serde::{Deserialize, Serialize};

use crate::actions::check_closed;
use crate::{LibraryError, free_path};

const TRASH: &str = ".trash";
const NOTE: &str = "origin.json";

#[derive(Serialize, Deserialize)]
struct Note {
    /// Relative to the library, so the library can move to another place.
    original: PathBuf,
    deleted: SystemTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trashed {
    /// Where it is now.
    pub path: PathBuf,
    /// Relative to the library.
    pub original: PathBuf,
    pub deleted: SystemTime,
    pub is_folder: bool,
}

/// Moves a file or folder of the library into the trash.
pub fn discard(root: &Path, path: &Path) -> Result<(), LibraryError> {
    check_closed(path)?;
    let now = SystemTime::now();
    let time = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    fs::create_dir_all(root.join(TRASH))?;
    let folder = free_path(&root.join(TRASH), &time.as_millis().to_string());
    fs::create_dir(&folder)?;
    let note = Note {
        original: path.strip_prefix(root).unwrap_or(path).to_owned(),
        deleted: now,
    };
    let target = folder.join(path.file_name().unwrap_or_default());
    // The note first. A design without a note would be lost.
    let result = save_json(&note, &folder.join(NOTE))
        .map_err(|error| LibraryError::Io(io::Error::other(error)))
        .and_then(|()| Ok(fs::rename(path, target)?));
    if result.is_err() {
        // Only the note can be inside.
        let _ = fs::remove_file(folder.join(NOTE));
        let _ = fs::remove_dir(&folder);
    }
    result
}

/// What is in the trash, the newest first.
pub fn trash(root: &Path) -> Vec<Trashed> {
    let folders = fs::read_dir(root.join(TRASH)).into_iter().flatten();
    let mut found: Vec<_> = folders
        .filter_map(|folder| read(&folder.ok()?.path()))
        .collect();
    found.sort_by_key(|trashed| std::cmp::Reverse(trashed.deleted));
    found
}

fn read(folder: &Path) -> Option<Trashed> {
    let note: Note = serde_json::from_slice(&fs::read(folder.join(NOTE)).ok()?).ok()?;
    let path = folder.join(note.original.file_name()?);
    Some(Trashed {
        is_folder: fs::metadata(&path).ok()?.is_dir(),
        path,
        original: note.original,
        deleted: note.deleted,
    })
}

/// Puts it back and returns its path. Missing folders are created again.
pub fn restore(root: &Path, trashed: &Trashed) -> Result<PathBuf, LibraryError> {
    // The note is only a file, so it could contain anything.
    let is_inside = trashed
        .original
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    let wanted = match is_inside {
        true => root.join(&trashed.original),
        false => root.join(trashed.path.file_name().unwrap_or_default()),
    };
    let folder = wanted.parent().unwrap_or(root);
    fs::create_dir_all(folder)?;
    let name = wanted.file_name().unwrap_or_default().to_string_lossy();
    let target = free_path(folder, &name);
    fs::rename(&trashed.path, &target)?;
    if let Some(folder) = trashed.path.parent() {
        let _ = fs::remove_file(folder.join(NOTE));
        let _ = fs::remove_dir(folder);
    }
    Ok(target)
}

/// Deletes exactly these for good.
pub fn delete_forever(trashed: &[Trashed]) -> Result<(), LibraryError> {
    for path in trashed.iter().filter_map(|trashed| trashed.path.parent()) {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan;
    use crate::testing::Folder;

    #[test]
    fn deleted_designs_come_back_to_their_place() {
        let folder = Folder::new("trash");
        let root = &folder.path;
        let file = folder.write("Bank/App.dnk");
        discard(root, &file).unwrap();
        fs::write(folder.write("Bank/App.dnk"), "second").unwrap();
        discard(root, &file).unwrap();
        assert!(scan(root).unwrap().files.is_empty());
        fs::remove_dir(root.join("Bank")).unwrap();

        // The folder is gone, and later the name is taken.
        let [newest, oldest] = &trash(root)[..] else {
            panic!("two designs were deleted");
        };
        assert_eq!(restore(root, newest).unwrap(), file);
        assert_eq!(fs::read(&file).unwrap(), b"second");
        assert!(restore(root, oldest).unwrap().ends_with("Bank/App 2.dnk"));
        assert!(trash(root).is_empty());

        discard(root, &root.join("Bank")).unwrap();
        let found = trash(root);
        assert!(found[0].is_folder);
        delete_forever(&found).unwrap();
        assert!(trash(root).is_empty());
        assert!(!folder.has("Bank"));
    }

    #[test]
    fn a_note_cannot_lead_out_of_the_library() {
        let folder = Folder::new("note");
        let trashed = Trashed {
            path: folder.write(".trash/1/App.dnk"),
            original: "../../App.dnk".into(),
            deleted: SystemTime::now(),
            is_folder: false,
        };
        let restored = restore(&folder.path, &trashed).unwrap();
        assert_eq!(restored, folder.path.join("App.dnk"));
    }
}
