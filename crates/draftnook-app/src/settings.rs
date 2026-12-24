//! What the user decided once for all files.

use std::fs;
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use draftnook_doc::Color;
use draftnook_file::FileError;
use draftnook_ui::{Theme, tokens};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What a step of the arrow keys can be.
pub const STEPS: RangeInclusive<f64> = 0.01..=1000.0;
pub const SCALES: [f32; 6] = [0.8, 0.9, 1.0, 1.25, 1.5, 2.0];

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    Light,
    /// Also for a name that only a newer version knows.
    #[default]
    #[serde(other)]
    Dark,
}

impl ThemeChoice {
    pub fn colors(self) -> &'static Theme {
        match self {
            Self::Light => &tokens::LIGHT,
            Self::Dark => &tokens::DARK,
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Unknown until the first start is finished.
    pub library: Option<PathBuf>,
    /// The colors of the interface. Designs keep their own.
    pub theme: ThemeChoice,
    /// How far the arrow keys move a layer.
    pub step: f64,
    /// The same with Shift.
    pub large_step: f64,
    /// The background of new designs.
    pub canvas: Color,
    /// The size of the interface, in addition to the setting of Windows.
    pub scale: f32,
    /// Whether AI agents and scripts may work on the open design.
    pub agents: bool,
    /// What they need to get in. Created when it is needed first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Entries of a newer version. They are written back, so it does not lose them.
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            library: None,
            theme: ThemeChoice::default(),
            step: 1.0,
            large_step: 10.0,
            canvas: Color::hex(0xE4E2DD),
            scale: 1.0,
            agents: false,
            token: None,
            unknown: Map::new(),
        }
    }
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
            Ok(json) => Ok(serde_json::from_slice::<Self>(&json)?.checked()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    /// Somebody can write any number into the file. A window at size 0 could not be
    /// repaired from inside.
    fn checked(mut self) -> Self {
        self.scale = self.scale.clamp(SCALES[0], SCALES[SCALES.len() - 1]);
        for step in [&mut self.step, &mut self.large_step] {
            *step = step.clamp(*STEPS.start(), *STEPS.end());
        }
        self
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
    fn an_unknown_theme_is_dark() {
        let theme = |json| serde_json::from_str::<Settings>(json).unwrap().theme;
        assert_eq!(theme("{}"), ThemeChoice::Dark);
        assert_eq!(theme(r#"{"theme": "sepia"}"#), ThemeChoice::Dark);
        assert_eq!(theme(r#"{"theme": "light"}"#), ThemeChoice::Light);
        let settings = Settings {
            theme: ThemeChoice::Light,
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(theme(&json), ThemeChoice::Light);
    }

    #[test]
    fn unknown_entries_stay_and_damaged_files_are_noticed() {
        let name = format!("draftnook-settings-{}.json", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_file(&path);
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());

        fs::write(
            &path,
            r#"{"library": "C:/designs", "scale": 0, "future": [1, 2]}"#,
        )
        .unwrap();
        let mut settings = Settings::load(&path).unwrap();
        assert_eq!(settings.library, Some("C:/designs".into()));
        assert!(!settings.agents);
        assert_eq!((settings.scale, settings.step), (0.8, 1.0));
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
