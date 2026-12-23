//! Marks a file as open, so a second window does not change it, too.
//!
//! The lock is a small file next to the design that Windows keeps locked while the app
//! runs. Windows opens the lock when the app ends, also after a crash. So a lock file that
//! was left behind blocks nobody.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Lock {
    path: PathBuf,
    /// Closing it opens the lock.
    _file: File,
}

/// Another window has the file open.
#[derive(Debug, PartialEq)]
pub struct InUse;

impl Lock {
    /// `None` if no lock is possible, for example in a folder that nobody can write to.
    /// Then the file can still be read.
    pub fn take(path: &Path) -> Result<Option<Self>, InUse> {
        let path = lock_path(path);
        let options = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path);
        let Ok(file) = options else {
            return Ok(None);
        };
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { path, _file: file })),
            Err(TryLockError::WouldBlock) => Err(InUse),
            Err(TryLockError::Error(_)) => Ok(None),
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // If it stays, it only looks untidy.
        let _ = fs::remove_file(&self.path);
    }
}

/// Whether a window has this file open right now.
pub fn is_in_use(path: &Path) -> bool {
    let file = File::options().write(true).open(lock_path(path));
    file.is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

/// The dot at the start hides it from the library.
fn lock_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.lock"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_can_be_open_only_once() {
        let folder = std::env::temp_dir().join(format!("draftnook-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("App.dnk");
        // Left behind by a crash.
        fs::write(lock_path(&path), "").unwrap();
        assert!(!is_in_use(&path));

        let lock = Lock::take(&path).unwrap().unwrap();
        assert!(is_in_use(&path));
        assert_eq!(Lock::take(&path).unwrap_err(), InUse);
        drop(lock);
        assert!(!is_in_use(&path));
        assert!(!lock_path(&path).exists());

        // Something that cannot be a lock file.
        fs::create_dir(lock_path(&path)).unwrap();
        assert!(Lock::take(&path).unwrap().is_none());
        assert!(!is_in_use(&path));
        fs::remove_dir_all(folder).unwrap();
    }
}
