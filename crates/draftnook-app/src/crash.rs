//! Writes down why the app crashed. A release build has no console that would show it.

use std::fs::{self, File};
use std::io::Write;
use std::panic;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The file of this run. It only exists after something went wrong, so its date says when.
#[derive(Clone)]
pub struct CrashLog {
    path: PathBuf,
}

impl CrashLog {
    pub fn new(folder: &Path) -> Self {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let time = now.unwrap_or_default().as_millis();
        let name = format!("{time}-{}.log", std::process::id());
        Self {
            path: folder.join(name),
        }
    }

    /// From now on, every panic is written down as well.
    pub fn watch_panics(&self) {
        let log = self.clone();
        let usual = panic::take_hook();
        panic::set_hook(Box::new(move |panic| {
            log.write(&panic.to_string());
            usual(panic);
        }));
    }

    /// Adds to the file. The app is about to end, so nobody can be told if this fails.
    pub fn write(&self, text: &str) {
        let _ = self.path.parent().map(fs::create_dir_all);
        if let Ok(mut file) = File::options().create(true).append(true).open(&self.path) {
            let version = env!("CARGO_PKG_VERSION");
            let _ = write!(file, "DraftNook {version}: {text}\n\n");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_stays_in_front_of_the_crash() {
        let folder = std::env::temp_dir().join(format!("draftnook-crash-{}", std::process::id()));
        let log = CrashLog::new(&folder);
        assert!(!folder.exists());
        log.write("the reason");
        log.write("the crash");
        let text = fs::read_to_string(&log.path).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        let [reason, crash] = ["the reason", "the crash"].map(|part| text.find(part).unwrap());
        assert!(reason < crash, "{text}");
    }
}
