//! What the user decided once for all files.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use draftnook_file::FileError;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Unknown until the first start is finished.
    pub library: Option<PathBuf>,
    /// Entries of a newer version. They are written back, so it does not lose them.
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

impl Settings {
    /// `%APPDATA%\DraftNook\settings.json`
    pub fn path() -> Option<PathBuf> {
        let folder = PathBuf::from(std::env::var_os("APPDATA")?);
        Some(folder.join("DraftNook").join("settings.json"))
    }

    /// Without a file, these are the default ones.
    pub fn load(path: &Path) -> Result<Self, FileError> {
        match fs::read(path) {
            Ok(json) => Ok(serde_json::from_slice(&json)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), FileError> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        draftnook_file::save_json(self, path)
    }
}

/// A good place for the library of somebody who does not want to think about it.
pub fn suggested_library() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
    Some(home.join("Documents").join("DraftNook"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_entries_stay_and_damaged_files_are_noticed() {
        let name = format!("draftnook-settings-{}.json", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_file(&path);
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());

        fs::write(&path, r#"{"library": "C:/designs", "future": [1, 2]}"#).unwrap();
        let mut settings = Settings::load(&path).unwrap();
        assert_eq!(settings.library, Some("C:/designs".into()));
        settings.library = Some("D:/designs".into());
        settings.save(&path).unwrap();
        let json: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(json["future"], serde_json::json!([1, 2]));
        assert_eq!(json["library"], "D:/designs");

        fs::write(&path, "{ half").unwrap();
        assert!(Settings::load(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}
