//! What the files cannot say themselves: stars, and what was opened last.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use draftnook_file::{FileError, save_json};
use serde::{Deserialize, Serialize};

const FILE: &str = "library.json";
const MAX_RECENT: usize = 30;

/// All paths are relative to the library, so it can move to another place.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Index {
    stars: BTreeSet<PathBuf>,
    /// The last one first.
    recent: Vec<PathBuf>,
}

impl Index {
    /// A missing or damaged file is no problem, because no design is lost with it.
    pub fn load(root: &Path) -> Self {
        let json = fs::read(root.join(FILE)).unwrap_or_default();
        serde_json::from_slice(&json).unwrap_or_default()
    }

    /// Reads the file again first, because another window may have changed it.
    fn change(root: &Path, change: impl FnOnce(&mut Self)) -> Result<Self, FileError> {
        let old = Self::load(root);
        let mut index = old.clone();
        change(&mut index);
        if index != old {
            save_json(&index, &root.join(FILE))?;
        }
        Ok(index)
    }

    /// Remembers that a design was opened. Files outside of the library are ignored.
    pub fn opened(root: &Path, path: &Path) -> Result<Self, FileError> {
        Self::change(root, |index| {
            if let Ok(path) = path.strip_prefix(root) {
                index.recent.retain(|other| other != path);
                index.recent.insert(0, path.to_owned());
                index.recent.truncate(MAX_RECENT);
            }
        })
    }

    pub fn set_star(root: &Path, path: &Path, star: bool) -> Result<Self, FileError> {
        Self::change(root, |index| {
            if let Ok(path) = path.strip_prefix(root) {
                match star {
                    true => index.stars.insert(path.to_owned()),
                    false => index.stars.remove(path),
                };
            }
        })
    }

    /// Follows a file, or a folder with everything inside.
    pub fn moved(root: &Path, old: &Path, new: &Path) -> Result<Self, FileError> {
        Self::change(root, |index| {
            let (Ok(old), Ok(new)) = (old.strip_prefix(root), new.strip_prefix(root)) else {
                return;
            };
            let follow = |path: PathBuf| match path.strip_prefix(old) {
                // Joining an empty path would add a slash at the end.
                Ok(inner) if inner.as_os_str().is_empty() => new.to_owned(),
                Ok(inner) => new.join(inner),
                Err(_) => path,
            };
            index.stars = std::mem::take(&mut index.stars)
                .into_iter()
                .map(follow)
                .collect();
            index.recent = std::mem::take(&mut index.recent)
                .into_iter()
                .map(follow)
                .collect();
        })
    }

    pub fn is_starred(&self, root: &Path, path: &Path) -> bool {
        path.strip_prefix(root)
            .is_ok_and(|path| self.stars.contains(path))
    }

    /// The place in the list of recent designs. 0 is the last one.
    pub fn recency(&self, root: &Path, path: &Path) -> Option<usize> {
        let path = path.strip_prefix(root).ok()?;
        self.recent.iter().position(|other| other == path)
    }
}

/// Whether all words of the search appear in the name or the folders.
pub fn matches(root: &Path, path: &Path, search: &str) -> bool {
    let path = path.strip_prefix(root).unwrap_or(path);
    let path = path.with_extension("").to_string_lossy().to_lowercase();
    search
        .to_lowercase()
        .split_whitespace()
        .all(|word| path.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn stars_and_recent_designs_follow_a_folder() {
        let folder = Folder::new("index");
        let root = &folder.path;
        let [app, other] = ["Bank/App.dnk", "Other.dnk"].map(|path| root.join(path));
        Index::set_star(root, &app, true).unwrap();
        for path in [&app, &other, &app, Path::new("D:/elsewhere.dnk")] {
            Index::opened(root, path).unwrap();
        }
        let new = root.join("Money");
        let index = Index::moved(root, &root.join("Bank"), &new).unwrap();
        let app = new.join("App.dnk");
        assert!(index.is_starred(root, &app));
        assert_eq!(index.recency(root, &app), Some(0));
        assert_eq!(index.recency(root, &other), Some(1));
        assert_eq!(index.recent.len(), 2);
        assert_eq!(Index::load(root), index);

        fs::write(root.join(FILE), "{ half").unwrap();
        assert_eq!(Index::load(root), Index::default());
        assert!(
            Index::set_star(root, &app, true)
                .unwrap()
                .is_starred(root, &app)
        );
    }

    #[test]
    fn the_search_covers_names_and_folders() {
        let root = Path::new("C:/designs");
        let path = root.join("Bank/App Startseite.dnk");
        for search in ["", "app", "BANK start", "seite"] {
            assert!(matches(root, &path, search), "{search}");
        }
        for search in ["dnk", "designs", "app x"] {
            assert!(!matches(root, &path, search), "{search}");
        }
    }
}
