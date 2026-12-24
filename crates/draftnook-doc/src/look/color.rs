//! A color, maybe from a variable, and its text in a file.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::VariableId;

/// A color in sRGB. Each part goes from 0 to 1, and alpha 0 is fully transparent.
///
/// As text it is `#RRGGBBAA`, also in files. That rounds each part to 256 steps. In files,
/// `@` and a number follow if it comes from a variable.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Color {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
    /// Where the color comes from. The other fields then hold its last known value, which
    /// also counts if the variable is gone.
    pub variable: Option<VariableId>,
}

impl Color {
    pub const fn new([red, green, blue, alpha]: [f32; 4]) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
            variable: None,
        }
    }

    /// The same color, without its variable.
    pub const fn plain(self) -> Self {
        Self {
            variable: None,
            ..self
        }
    }

    /// An opaque color from its hex notation: `Color::hex(0xF2A33A)`.
    pub const fn hex(rgb: u32) -> Self {
        let [_, red, green, blue] = rgb.to_be_bytes();
        Self {
            red: red as f32 / 255.0,
            green: green as f32 / 255.0,
            blue: blue as f32 / 255.0,
            alpha: 1.0,
            variable: None,
        }
    }

    /// From `#RRGGBB` or `#RRGGBBAA`, as other programs write colors.
    pub fn from_web(text: &str) -> Option<Self> {
        match text.len() == "#RRGGBB".len() {
            true => format!("{text}FF").parse().ok(),
            false => text.parse().ok(),
        }
    }

    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }

    /// Red, green, blue and alpha from 0 to 255.
    pub fn to_bytes(self) -> [u8; 4] {
        [self.red, self.green, self.blue, self.alpha]
            .map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    pub(crate) fn is_finite(self) -> bool {
        let parts = [self.red, self.green, self.blue, self.alpha];
        parts.iter().all(|part| part.is_finite())
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("#")?;
        for part in self.to_bytes() {
            write!(f, "{part:02X}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidColor;

impl fmt::Display for InvalidColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a color looks like #RRGGBBAA")
    }
}

impl std::error::Error for InvalidColor {}

impl FromStr for Color {
    type Err = InvalidColor;

    fn from_str(text: &str) -> Result<Self, InvalidColor> {
        let digits = text.strip_prefix('#').ok_or(InvalidColor)?;
        let is_hex = digits.len() == 8 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        let value = u32::from_str_radix(digits, 16).ok().filter(|_| is_hex);
        let value = value.ok_or(InvalidColor)?;
        let [.., alpha] = value.to_be_bytes();
        Ok(Self::hex(value >> 8).with_alpha(f32::from(alpha) / 255.0))
    }
}

impl From<Color> for String {
    fn from(color: Color) -> Self {
        match color.variable {
            Some(VariableId(id)) => format!("{color}@{id}"),
            None => color.to_string(),
        }
    }
}

impl TryFrom<String> for Color {
    type Error = InvalidColor;

    fn try_from(text: String) -> Result<Self, InvalidColor> {
        let Some((color, id)) = text.split_once('@') else {
            return text.parse();
        };
        let id = id.parse().map_err(|_| InvalidColor)?;
        Ok(Self {
            variable: Some(VariableId(id)),
            ..color.parse()?
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_can_be_written_and_read() {
        let color = Color::hex(0xF2A33A).with_alpha(128.0 / 255.0);
        assert_eq!(color.to_string(), "#F2A33A80");
        assert_eq!("#F2A33A80".parse(), Ok(color));
        for text in ["", "F2A33A80", "#F2A33A", "#+2A33A80", "#ÄF2A33A"] {
            assert_eq!(text.parse::<Color>(), Err(InvalidColor), "{text}");
        }
        assert_eq!(Color::from_web("#F2A33A80"), Some(color));
        assert_eq!(Color::from_web("#f2a33a"), Some(Color::hex(0xF2A33A)));
        for text in ["", "F2A33A8", "#F2A33", "#+2A33A", "#F2A33A8"] {
            assert_eq!(Color::from_web(text), None, "{text}");
        }
        let bound = Color {
            variable: Some(VariableId(7)),
            ..color
        };
        let text = String::from(bound);
        assert_eq!(text, "#F2A33A80@7");
        assert_eq!(Color::try_from(text), Ok(bound));
        assert_eq!(Color::try_from("#F2A33A80@x".to_owned()), Err(InvalidColor));
    }
}
