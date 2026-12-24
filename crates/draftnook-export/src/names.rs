//! Names for exported files.

use std::collections::BTreeSet;

/// Longer names can be refused, because Windows limits the length of the whole path.
const MAX_CHARS: usize = 100;

/// Windows still reserves these names for devices, with every ending.
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Gives every file a name that Windows accepts, and that no other one has.
#[derive(Debug, Default)]
pub struct FileNames {
    /// In lower case, because Windows sees no difference there.
    used: BTreeSet<String>,
}

impl FileNames {
    pub fn add(&mut self, layer: &str, suffix: &str, ending: &str) -> String {
        let stem = safe(&format!("{layer}{suffix}"));
        let numbers = (2..).map(|number| format!("{stem} {number}.{ending}"));
        let names = std::iter::once(format!("{stem}.{ending}")).chain(numbers);
        let mut free = names.filter(|name| self.used.insert(name.to_lowercase()));
        // The numbers never end.
        free.next().unwrap_or_default()
    }
}

fn safe(name: &str) -> String {
    let is_forbidden = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    let name = name.replace(is_forbidden, "-");
    let name: String = name.trim().chars().take(MAX_CHARS).collect();
    // Windows removes dots and spaces at the end, and then the file has another name.
    let name = name.trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return "Layer".to_owned();
    }
    let (device, _) = name.split_once('.').unwrap_or((name, ""));
    let is_reserved = |reserved: &str| device.trim_end().eq_ignore_ascii_case(reserved);
    match RESERVED.iter().any(|reserved| is_reserved(reserved)) {
        true => format!("_{name}"),
        false => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_allowed_on_windows() {
        for (layer, expected) in [
            (r#"Card: "A/B""#, "Card- -A-B-"),
            ("CON", "_CON"),
            ("com1.old", "_com1.old"),
            ("Console", "Console"),
            ("", "Layer"),
            (" .. ", "Layer"),
            ("End. ", "End"),
            ("Größe 🎨", "Größe 🎨"),
        ] {
            assert_eq!(safe(layer), expected, "{layer}");
        }
        assert_eq!(safe(&"ä".repeat(300)).chars().count(), MAX_CHARS);
    }

    #[test]
    fn equal_names_get_a_number() {
        let mut names = FileNames::default();
        assert_eq!(names.add("Home", "@2x", "png"), "Home@2x.png");
        assert_eq!(names.add("home", "@2x", "png"), "home@2x 2.png");
        assert_eq!(names.add("Home", "@2x", "png"), "Home@2x 3.png");
        assert_eq!(names.add("Home", "@2x", "jpg"), "Home@2x.jpg");
    }

    #[test]
    fn windows_creates_the_files() {
        let folder = std::env::temp_dir().join(format!("draftnook-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut names = FileNames::default();
        for layer in [r#"Card: "A/B""#, "CON", "", "nul.png", "a\tb", "x."] {
            let name = names.add(layer, "", "png");
            std::fs::write(folder.join(&name), "x").unwrap();
            let mut found = std::fs::read_dir(&folder).unwrap();
            let exists = found.any(|entry| entry.unwrap().file_name() == *name);
            assert!(exists, "{name}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
