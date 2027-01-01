//! What the user decided once for all files.

use std::fs;
use std::io;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use draftnook_doc::{Color, MaskFade};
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

/// Which icon library opens by default in the left-rail Icons panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconSet {
    Phosphor,
    Tabler,
    FluentUi,
    Remix,
    Bootstrap,
    Heroicons,
    Octicons,
    Devicon,
    /// Also for a name that only a newer version knows.
    #[default]
    #[serde(other)]
    Lucide,
}

impl IconSet {
    /// All icon sets in display order.
    pub const ALL: [Self; 9] = [
        Self::Lucide,
        Self::Phosphor,
        Self::Tabler,
        Self::FluentUi,
        Self::Remix,
        Self::Bootstrap,
        Self::Heroicons,
        Self::Octicons,
        Self::Devicon,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Lucide => "Lucide",
            Self::Phosphor => "Phosphor",
            Self::Tabler => "Tabler",
            Self::FluentUi => "Fluent UI",
            Self::Remix => "Remix Icon",
            Self::Bootstrap => "Bootstrap Icons",
            Self::Heroicons => "Heroicons",
            Self::Octicons => "Octicons",
            Self::Devicon => "Devicon",
        }
    }
}

/// One user-saved mask fade preset persisted across all designs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FadePreset {
    pub name: String,
    pub fade: MaskFade,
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
    /// The size of the interface, in addition to the system scale.
    pub scale: f32,
    /// The default icon library shown in the Icons panel.
    pub icon_set: IconSet,
    /// Whether AI agents and scripts may work on the open design.
    pub agents: bool,
    /// What they need to get in. Created when it is needed first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Reusable mask fade presets saved by the user.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fade_presets: Vec<FadePreset>,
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
            icon_set: IconSet::default(),
            agents: false,
            token: None,
            fade_presets: Vec::new(),
            unknown: Map::new(),
        }
    }
}

impl Settings {
    /// The user's settings file.
    pub fn path() -> Option<PathBuf> {
        let folder = if cfg!(windows) {
            windows_app_folder("APPDATA")?
        } else {
            data_folder()?
        };
        Some(folder.join("settings.json"))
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
        self.fade_presets
            .retain(|preset| !preset.name.trim().is_empty() && preset.fade.is_valid());
        self
    }

    /// Writes only what is different from `saved`, the state of the last time. Another window
    /// can have changed the rest of the file since then.
    pub fn save(&self, saved: &Self, path: &Path) -> Result<(), FileError> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file: Map<String, Value> = match fs::read(path) {
            Ok(json) => serde_json::from_slice(&json)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return draftnook_file::save_json(self, path);
            }
            Err(error) => return Err(error.into()),
        };
        let (old, new) = (saved.entries()?, self.entries()?);
        file.retain(|name, _| new.contains_key(name) || !old.contains_key(name));
        let changed = new.into_iter();
        file.extend(changed.filter(|(name, value)| old.get(name) != Some(value)));
        draftnook_file::save_json(&file, path)
    }

    /// As they are in the file.
    fn entries(&self) -> Result<Map<String, Value>, FileError> {
        Ok(serde_json::from_value(serde_json::to_value(self)?)?)
    }
}

/// Where crash logs and recovery copies are stored.
pub fn data_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        windows_app_folder("LOCALAPPDATA")
    } else {
        Some(
            home_folder()?
                .join("Library")
                .join("Application Support")
                .join("DraftNook"),
        )
    }
}

fn windows_app_folder(variable: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os(variable)?).join("DraftNook"))
}

fn home_folder() -> Option<PathBuf> {
    let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(variable)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

/// A good place for the library of somebody who does not want to think about it.
pub fn suggested_library() -> Option<PathBuf> {
    Some(home_folder()?.join("Documents").join("DraftNook"))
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
    fn an_unknown_icon_set_is_lucide() {
        let icon_set = |json: &str| serde_json::from_str::<Settings>(json).unwrap().icon_set;
        assert_eq!(icon_set("{}"), IconSet::Lucide);
        assert_eq!(icon_set(r#"{"icon_set": "future-pack"}"#), IconSet::Lucide);
        for set in IconSet::ALL {
            let settings = Settings {
                icon_set: set,
                ..Settings::default()
            };
            let json = serde_json::to_string(&settings).unwrap();
            assert_eq!(icon_set(&json), set);
        }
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
        let old = Settings::load(&path).unwrap();
        let mut settings = old.clone();
        assert_eq!(settings.library, Some("C:/designs".into()));
        assert!(!settings.agents);
        assert_eq!((settings.scale, settings.step), (0.8, 1.0));
        settings.library = Some("D:/designs".into());
        settings.save(&old, &path).unwrap();
        let json: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(json["future"], serde_json::json!([1, 2]));
        assert_eq!(json["library"], "D:/designs");

        fs::write(&path, "{ half").unwrap();
        assert!(Settings::load(&path).is_err());
        assert!(settings.save(&old, &path).is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn two_windows_keep_the_changes_of_each_other() {
        let name = format!("draftnook-two-windows-{}.json", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_file(&path);
        let start = Settings {
            token: Some("old".to_owned()),
            ..Settings::default()
        };
        start.save(&start, &path).unwrap();

        let (mut one, mut two) = (start.clone(), start.clone());
        one.token = Some("new".to_owned());
        one.step = 5.0;
        one.save(&start, &path).unwrap();
        two.theme = ThemeChoice::Light;
        two.save(&start, &path).unwrap();
        let both = Settings {
            theme: ThemeChoice::Light,
            ..one.clone()
        };
        assert_eq!(Settings::load(&path).unwrap(), both);

        let without = Settings {
            token: None,
            ..one.clone()
        };
        without.save(&one, &path).unwrap();
        assert_eq!(Settings::load(&path).unwrap().token, None);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn fade_presets_roundtrip_and_filter_invalid() {
        use draftnook_doc::FadeStop;

        let valid = FadePreset {
            name: "Hero Banner".to_owned(),
            fade: MaskFade {
                x: vec![
                    FadeStop::new(0.05, 0.0),
                    FadeStop::new(0.45, 1.0),
                    FadeStop::new(0.55, 1.0),
                    FadeStop::new(0.95, 0.0),
                ],
                y: vec![FadeStop::new(0.45, 1.0), FadeStop::new(0.95, 0.0)],
            },
        };
        let blank_name = FadePreset {
            name: "   ".to_owned(),
            fade: MaskFade::bottom_fade(),
        };
        let unsorted = FadePreset {
            name: "Broken".to_owned(),
            fade: MaskFade {
                x: vec![FadeStop::new(0.8, 1.0), FadeStop::new(0.2, 0.0)],
                y: vec![],
            },
        };
        let settings = Settings {
            fade_presets: vec![valid.clone(), blank_name, unsorted],
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let loaded = serde_json::from_str::<Settings>(&json).unwrap().checked();
        assert_eq!(loaded.fade_presets, vec![valid]);
    }
}
