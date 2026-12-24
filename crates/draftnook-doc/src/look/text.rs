//! The content of a text layer and its one style.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::node::is_length;

/// The text of a layer. All of it has the same style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextContent {
    /// Paragraphs end with `\n`.
    pub text: String,
    /// The name of the font, even if it is not installed.
    pub family: String,
    /// From 100 (thin) to 900 (black). 400 is regular.
    pub weight: u16,
    pub size: f64,
    #[serde(default)]
    pub italic: bool,
    /// From one baseline to the next. `None` depends on the size.
    pub line_height: Option<f64>,
    /// Room between two letters, in percent of the size.
    #[serde(default)]
    pub letter_spacing: f64,
    /// All digits have the same width, so that numbers in a table stand below each other.
    /// Fonts without such digits ignore this.
    #[serde(default)]
    pub tabular_numbers: bool,
    /// Room between two paragraphs, in addition to the line height.
    #[serde(default)]
    pub paragraph_spacing: f64,
    pub align: TextAlign,
    /// Where the text goes if the layer is higher than its lines.
    #[serde(default)]
    pub vertical: VerticalAlign,
    /// Only for display. `text` keeps what was typed.
    #[serde(default)]
    pub case: TextCase,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strikethrough: bool,
    #[serde(default)]
    pub list: TextList,
    /// Shows only this many lines and ends with "…". `None` shows everything.
    #[serde(default)]
    pub max_lines: Option<u32>,
    pub sizing: TextSizing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VerticalAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextCase {
    #[default]
    Original,
    Upper,
    Lower,
    /// Each word starts with a capital letter.
    Title,
}

/// What stands in front of each paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextList {
    #[default]
    None,
    Bullets,
    Numbers,
}

/// Which sides of the layer follow the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextSizing {
    /// As wide as the longest line. Only `\n` starts a new one.
    AutoWidth,
    /// Lines end at the width of the layer, and the height follows.
    AutoHeight,
    Fixed,
}

impl TextContent {
    /// The font that is part of the app.
    pub const DEFAULT_FAMILY: &str = "Inter";
    pub const DEFAULT_SIZE: f64 = 16.0;
    pub const SIZES: RangeInclusive<f64> = 1.0..=10_000.0;
    /// Of `letter_spacing`. Below that, letters would lie on top of each other.
    pub const LETTER_SPACINGS: RangeInclusive<f64> = -50.0..=1000.0;
    /// The automatic line height, relative to the size.
    const LINE_HEIGHT: f64 = 1.2;
    pub const WEIGHTS: RangeInclusive<u16> = 1..=1000;
    /// In bytes. Longer texts would make every key press slow.
    pub const MAX_BYTES: usize = 100_000;

    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            family: Self::DEFAULT_FAMILY.to_owned(),
            weight: 400,
            size: Self::DEFAULT_SIZE,
            italic: false,
            line_height: None,
            letter_spacing: 0.0,
            tabular_numbers: false,
            paragraph_spacing: 0.0,
            align: TextAlign::Left,
            vertical: VerticalAlign::Top,
            case: TextCase::Original,
            underline: false,
            strikethrough: false,
            list: TextList::None,
            max_lines: None,
            sizing: TextSizing::AutoWidth,
        }
    }

    pub fn used_line_height(&self) -> f64 {
        self.line_height.unwrap_or(Self::LINE_HEIGHT * self.size)
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.text.len() <= Self::MAX_BYTES
            && Self::SIZES.contains(&self.size)
            && Self::WEIGHTS.contains(&self.weight)
            && Self::LETTER_SPACINGS.contains(&self.letter_spacing)
            && is_length(self.paragraph_spacing)
            && self.max_lines != Some(0)
            && self
                .line_height
                .is_none_or(|height| is_length(height) && height >= 1.0)
    }
}
