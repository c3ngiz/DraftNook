//! How a layer is exported: the format, the size and the quality.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::node::is_length;

/// One file that is written when the layer is exported.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportSetting {
    pub format: ExportFormat,
    pub scale: ExportScale,
    /// Stands behind the name of the layer in the name of the file.
    pub suffix: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    Png,
    /// `quality` goes from 1 to 100.
    Jpg {
        quality: u8,
    },
    /// `text` keeps text that can be edited. It looks different where the font is missing.
    /// Otherwise, its letters become shapes.
    Svg {
        text: bool,
    },
    Pdf,
}

/// The size of a picture. As text it is `2x`, `512w` or `512h`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ExportScale {
    /// Pixels for each unit of the page.
    Factor(f64),
    /// In pixels. The other side follows.
    Width(f64),
    Height(f64),
}

impl ExportFormat {
    pub fn ending(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg { .. } => "jpg",
            Self::Svg { .. } => "svg",
            Self::Pdf => "pdf",
        }
    }
}

impl ExportSetting {
    pub fn new(scale: f64) -> Self {
        let scale = ExportScale::Factor(scale);
        // Browsers and tools know names like "home@2x.png".
        let suffix = match scale {
            ExportScale::Factor(1.0) => String::new(),
            scale => format!("@{scale}"),
        };
        Self {
            format: ExportFormat::Png,
            scale,
            suffix,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let quality = match self.format {
            ExportFormat::Jpg { quality } => quality,
            ExportFormat::Png | ExportFormat::Svg { .. } | ExportFormat::Pdf => 100,
        };
        (1..=100).contains(&quality) && self.scale.is_valid()
    }
}

impl ExportScale {
    fn is_valid(self) -> bool {
        let (Self::Factor(number) | Self::Width(number) | Self::Height(number)) = self;
        is_length(number) && number > 0.0
    }
}

impl fmt::Display for ExportScale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Factor(factor) => write!(f, "{factor}x"),
            Self::Width(width) => write!(f, "{width}w"),
            Self::Height(height) => write!(f, "{height}h"),
        }
    }
}

/// The text is no scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidScale;

impl FromStr for ExportScale {
    type Err = InvalidScale;

    /// A number alone is a factor.
    fn from_str(text: &str) -> Result<Self, InvalidScale> {
        let text = text.trim().to_lowercase().replace(',', ".");
        let (number, kind): (_, fn(f64) -> Self) = if let Some(number) = text.strip_suffix('w') {
            (number, Self::Width)
        } else if let Some(number) = text.strip_suffix('h') {
            (number, Self::Height)
        } else {
            (text.strip_suffix('x').unwrap_or(&text), Self::Factor)
        };
        let number = number.trim().parse().map_err(|_| InvalidScale)?;
        Some(kind(number))
            .filter(|scale| scale.is_valid())
            .ok_or(InvalidScale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_is_easy_to_type() {
        use ExportScale::{Factor, Height, Width};
        for (text, scale) in [
            ("2x", Factor(2.0)),
            ("0,5", Factor(0.5)),
            (" 512 W ", Width(512.0)),
            ("300h", Height(300.0)),
        ] {
            assert_eq!(text.parse(), Ok(scale), "{text}");
            assert_eq!(scale.to_string().parse(), Ok(scale));
        }
        for text in ["", "x", "0x", "-1x", "2y", "infx", "NaN"] {
            assert_eq!(text.parse::<ExportScale>(), Err(InvalidScale), "{text}");
        }
        assert_eq!(ExportSetting::new(2.0).suffix, "@2x");
        assert_eq!(ExportSetting::new(1.0).suffix, "");
    }
}
