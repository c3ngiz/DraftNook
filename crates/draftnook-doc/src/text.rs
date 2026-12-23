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
    /// From one baseline to the next. `None` depends on the size.
    pub line_height: Option<f64>,
    pub align: TextAlign,
    pub sizing: TextSizing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justified,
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
    pub const SIZES: RangeInclusive<f64> = 1.0..=10_000.0;
    pub const WEIGHTS: RangeInclusive<u16> = 1..=1000;
    /// In bytes. Longer texts would make every key press slow.
    pub const MAX_BYTES: usize = 100_000;

    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            family: Self::DEFAULT_FAMILY.to_owned(),
            weight: 400,
            size: 16.0,
            line_height: None,
            align: TextAlign::Left,
            sizing: TextSizing::AutoWidth,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.text.len() <= Self::MAX_BYTES
            && Self::SIZES.contains(&self.size)
            && Self::WEIGHTS.contains(&self.weight)
            && self
                .line_height
                .is_none_or(|height| is_length(height) && height >= 1.0)
    }
}
