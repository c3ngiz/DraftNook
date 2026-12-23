use std::path::{Path, PathBuf};

use crate::LibraryError;

/// Windows refuses some names, and changes others silently.
pub(crate) fn check_name(name: &str) -> Result<(), LibraryError> {
    let error = if name.trim().is_empty() {
        "A name cannot be empty."
    } else if name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        || name.contains(char::is_control)
    {
        "A name cannot contain any of these characters: < > : \" / \\ | ? *"
    } else if name.ends_with(['.', ' ']) {
        "A name cannot end with a dot or a space."
    } else if name.starts_with('.') {
        "A name cannot start with a dot, because the library hides such files."
    } else if name.chars().count() > 200 {
        "The name is too long."
    } else if is_reserved(name) {
        "Windows needs this name for itself."
    } else {
        return Ok(());
    };
    Err(LibraryError::Name(error))
}

/// Names of devices from the time of MS-DOS, also with an ending.
fn is_reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_uppercase();
    let is_numbered = |device: &str| {
        let number = stem.strip_prefix(device).unwrap_or_default();
        matches!(number.as_bytes(), [b'1'..=b'9'])
    };
    ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || is_numbered("COM")
        || is_numbered("LPT")
}

/// A path in the folder that is not taken: `Bank.dnk`, `Bank 2.dnk` and so on.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if ending.eq_ignore_ascii_case("dnk") => (stem, ".dnk"),
        _ => (name, ""),
    };
    let numbered = (2..).map(|number| format!("{stem} {number}{ending}"));
    let mut names = [name.to_owned()].into_iter().chain(numbered);
    // Without an answer, the path counts as taken, so nothing is ever overwritten.
    let is_free = |path: &PathBuf| path.try_exists().is_ok_and(|exists| !exists);
    let path = names
        .by_ref()
        .take(10_000)
        .map(|name| folder.join(name))
        .find(is_free);
    path.unwrap_or_else(|| folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn names_that_windows_forbids_are_refused() {
        for name in [
            "", " ", "a/b", "a\\b", "a:b", "end.", "end ", "con", "NUL.txt", "Com1", ".git",
        ] {
            assert!(check_name(name).is_err(), "{name}");
        }
        for name in ["Bank", "v1.2", "Entwürfe 🎨", "Console", "COM10", "a.b.c"] {
            assert!(check_name(name).is_ok(), "{name}");
        }
        assert!(check_name(&"a".repeat(201)).is_err());
    }

    #[test]
    fn taken_names_get_a_number() {
        let folder = Folder::new("names");
        let next = |name| {
            let path = free_path(&folder.path, name);
            path.file_name().unwrap().to_string_lossy().into_owned()
        };
        assert_eq!(next("App.dnk"), "App.dnk");
        folder.write("App.dnk");
        assert_eq!(next("app.dnk"), "app 2.dnk");
        folder.write("App 2.dnk");
        assert_eq!(next("App.dnk"), "App 3.dnk");
        folder.write("v1.2/x");
        assert_eq!(next("v1.2"), "v1.2 2");
    }
}
