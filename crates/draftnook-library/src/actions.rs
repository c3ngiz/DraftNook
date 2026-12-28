//! Changes files and folders. Nothing here ever overwrites something.

use std::fs;
use std::path::{Path, PathBuf};
use std::{fmt, io};

use draftnook_file::is_in_use;

use crate::names::{check_name, free_path};
use crate::scan;

#[derive(Debug)]
pub enum LibraryError {
    /// Windows does not allow the name. The text says why.
    Name(&'static str),
    /// Something else has the name already.
    Taken(String),
    /// It is open in a window. For a folder, something inside of it is.
    InUse(String),
    /// A folder cannot go into itself.
    IntoItself,
    Io(io::Error),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(reason) => f.write_str(reason),
            Self::Taken(name) => write!(f, "“{name}” exists already. Choose another name."),
            Self::InUse(name) => write!(f, "“{name}” is open. Close it first."),
            Self::IntoItself => f.write_str("A folder cannot be moved into itself."),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<io::Error> for LibraryError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// A window would go on saving to the old place, and so bring the design back there.
pub(crate) fn check_closed(path: &Path) -> Result<(), LibraryError> {
    let files = match path.is_dir() {
        true => scan(path)?
            .files
            .into_iter()
            .map(|entry| entry.path)
            .collect(),
        false => vec![path.to_owned()],
    };
    match files.iter().find(|file| is_in_use(file)) {
        Some(file) => Err(LibraryError::InUse(crate::name(file))),
        None => Ok(()),
    }
}

/// Returns the path of the new folder, which gets a number if the name is taken.
pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf, LibraryError> {
    check_name(name)?;
    let path = free_path(parent, name);
    fs::create_dir(&path)?;
    Ok(path)
}

/// `name` is without the ending. Returns the new path.
pub fn rename(path: &Path, name: &str) -> Result<PathBuf, LibraryError> {
    let name = name.trim();
    check_name(name)?;
    let target = match path.extension() {
        Some(ending) if path.is_file() => {
            path.with_file_name(format!("{name}.{}", ending.to_string_lossy()))
        }
        _ => path.with_file_name(name),
    };
    if rename_target_taken(path, &target)? {
        return Err(LibraryError::Taken(name.to_owned()));
    }
    check_closed(path)?;
    fs::rename(path, &target)?;
    Ok(target)
}

#[cfg(unix)]
fn rename_target_taken(path: &Path, target: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;

    let existing = match fs::symlink_metadata(target) {
        Ok(existing) => existing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    // macOS volumes can be case-sensitive. Check whether both names identify the same file.
    let source = fs::symlink_metadata(path)?;
    Ok(source.dev() != existing.dev() || source.ino() != existing.ino())
}

#[cfg(not(unix))]
fn rename_target_taken(path: &Path, target: &Path) -> io::Result<bool> {
    // For Windows, "app" and "App" are the same file. Then only the letters change.
    let is_same = path.to_string_lossy().to_lowercase() == target.to_string_lossy().to_lowercase();
    Ok(!is_same && target.try_exists()?)
}

/// Moves a file or folder into another folder. A taken name gets a number.
pub fn move_into(path: &Path, folder: &Path) -> Result<PathBuf, LibraryError> {
    if path.parent() == Some(folder) {
        return Ok(path.to_owned());
    }
    if folder.starts_with(path) {
        return Err(LibraryError::IntoItself);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let target = free_path(folder, &name);
    check_closed(path)?;
    fs::rename(path, &target)?;
    Ok(target)
}

/// Copies a file next to itself.
pub fn duplicate(path: &Path) -> Result<PathBuf, LibraryError> {
    let folder = path.parent().unwrap_or(Path::new(""));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let target = free_path(folder, &name);
    fs::copy(path, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn nothing_is_overwritten() {
        let folder = Folder::new("actions");
        let bank = create_folder(&folder.path, "Bank").unwrap();
        assert_eq!(
            create_folder(&folder.path, "Bank").unwrap(),
            folder.path.join("Bank 2")
        );
        let file = folder.write("App.dnk");
        folder.write("Other.dnk");
        fs::write(&file, "mine").unwrap();
        assert!(matches!(
            rename(&file, "Other"),
            Err(LibraryError::Taken(_))
        ));
        assert!(matches!(rename(&file, "a/b"), Err(LibraryError::Name(_))));
        #[cfg(unix)]
        if !folder.has("app.dnk") {
            let other = folder.write("app.dnk");
            assert!(matches!(rename(&file, "app"), Err(LibraryError::Taken(_))));
            assert_eq!(fs::read(&other).unwrap(), b"test");
            fs::remove_file(other).unwrap();
        }
        let file = rename(&file, "app").unwrap();
        assert!(folder.has("app.dnk"));
        assert!(duplicate(&file).unwrap().ends_with("app 2.dnk"));
        folder.write("Bank/app.dnk");
        let moved = move_into(&file, &bank).unwrap();
        assert_eq!(moved, bank.join("app 2.dnk"));
        assert_eq!(fs::read(&moved).unwrap(), b"mine");
        assert_eq!(fs::read(bank.join("app.dnk")).unwrap(), b"test");
        assert_eq!(move_into(&moved, &bank).unwrap(), moved);
    }

    #[test]
    fn open_designs_stay_where_they_are() {
        let folder = Folder::new("open");
        let file = folder.write("Bank/App.dnk");
        let bank = folder.path.join("Bank");
        let lock = draftnook_file::Lock::take(&file).unwrap();
        for result in [
            rename(&file, "New"),
            move_into(&file, &folder.path),
            rename(&bank, "Money"),
            crate::discard(&folder.path, &bank).map(|()| bank.clone()),
        ] {
            assert!(matches!(result, Err(LibraryError::InUse(_))));
        }
        assert!(folder.has("Bank/App.dnk"));
        drop(lock);
        rename(&bank, "Money").unwrap();
    }

    #[test]
    fn folders_move_with_their_content() {
        let folder = Folder::new("folders");
        folder.write("Bank/Old/A.dnk");
        let [bank, old] = ["Bank", "Bank/Old"].map(|path| folder.path.join(path));
        assert!(matches!(
            move_into(&bank, &old),
            Err(LibraryError::IntoItself)
        ));
        move_into(&old, &folder.path).unwrap();
        assert!(folder.has("Old/A.dnk"));
        // A dot in the name of a folder is no ending.
        let old = rename(&folder.path.join("Old"), "v1.2").unwrap();
        rename(&old, "v2").unwrap();
        assert!(folder.has("v2/A.dnk"));
    }
}
