//! Copies of unsaved work, for the case that the app crashes (S-14).
//!
//! Every running app has two files in the recovery folder: the copy, and a lock that
//! Windows opens when the app ends, no matter how. A copy whose lock is open was left
//! behind by a crash, because a normal end removes it.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::disk;

pub struct Recovery {
    path: PathBuf,
    // Holds the lock as long as this value exists.
    _lock: File,
}

impl Recovery {
    pub fn new(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let time = now.unwrap_or_default().as_millis();
        let path = folder.join(format!("{time}-{}.dnk", std::process::id()));
        let lock = File::create(path.with_extension("lock"))?;
        lock.try_lock()?;
        Ok(Self { path, _lock: lock })
    }

    /// Where the copy belongs.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Removes the copy, because the work is safe somewhere else.
    pub fn clear(&self) {
        // Nothing to do if there is no copy.
        let _ = fs::remove_file(&self.path);
    }

    /// Removes everything. For a normal end of the app.
    pub fn remove(self) {
        self.clear();
        let _ = fs::remove_file(self.path.with_extension("lock"));
    }
}

/// Unsaved work of an app that crashed.
pub struct Leftover {
    pub recovery: Recovery,
    pub recovered_at: SystemTime,
    /// The file that was open, if the work ever had one.
    pub original: Option<PathBuf>,
    pub saved_at: Option<SystemTime>,
}

impl Leftover {
    /// The newest copy that is worth asking about. Older ones stay for the next time.
    pub fn find(folder: &Path) -> Option<Self> {
        let locks = fs::read_dir(folder).ok()?.filter_map(Result::ok);
        let mut found: Vec<_> = locks.filter_map(|entry| Self::open(entry.path())).collect();
        found.sort_by_key(|leftover| leftover.recovered_at);
        while let Some(newest) = found.pop() {
            if is_newer(newest.recovered_at, newest.saved_at) {
                return Some(newest);
            }
            newest.recovery.remove();
        }
        None
    }

    fn open(lock_path: PathBuf) -> Option<Self> {
        if lock_path.extension()? != "lock" {
            return None;
        }
        let lock = File::open(&lock_path).ok()?;
        // Fails while the other app is still running.
        lock.try_lock().ok()?;
        let recovery = Recovery {
            path: lock_path.with_extension("dnk"),
            _lock: lock,
        };
        let Some(recovered_at) = modified(&recovery.path) else {
            recovery.remove();
            return None;
        };
        let original = disk::original(&recovery.path);
        Some(Self {
            recovered_at,
            saved_at: original.as_deref().and_then(modified),
            original,
            recovery,
        })
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

fn is_newer(recovered: SystemTime, saved: Option<SystemTime>) -> bool {
    saved.is_none_or(|saved| recovered > saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::sample;
    use std::time::Duration;

    #[test]
    fn only_newer_work_is_worth_a_question() {
        let noon = SystemTime::UNIX_EPOCH + Duration::from_secs(43_200);
        let later = noon + Duration::from_secs(5);
        assert!(is_newer(noon, None));
        assert!(is_newer(later, Some(noon)));
        assert!(!is_newer(noon, Some(noon)));
        assert!(!is_newer(noon, Some(later)));
    }

    #[test]
    fn work_is_found_after_the_app_ended_and_not_before() {
        let folder =
            std::env::temp_dir().join(format!("draftnook-recovery-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let recovery = Recovery::new(&folder).unwrap();
        let original = Path::new("C:/does not exist.dnk");
        crate::save_copy(&sample::cards(5), Some(original), recovery.path()).unwrap();
        assert!(Leftover::find(&folder).is_none(), "it still runs");
        // The end of a process closes its files, like this.
        drop(recovery);
        let found = Leftover::find(&folder).unwrap();
        assert_eq!(found.original.as_deref(), Some(original));
        assert_eq!(found.saved_at, None);
        assert!(crate::open(found.recovery.path()).is_ok());
        found.recovery.remove();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(folder).unwrap();
    }
}
