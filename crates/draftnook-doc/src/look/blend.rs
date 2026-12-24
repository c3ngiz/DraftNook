//! How the colors of a layer mix with what is behind it.

use serde::{Deserialize, Serialize};

/// How the colors of a layer or a fill are calculated together with those behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BlendMode {
    /// Covers what is behind it.
    #[default]
    Normal,
    Darken,
    Multiply,
    LinearBurn,
    ColorBurn,
    Lighten,
    Screen,
    /// Adds both colors.
    LinearDodge,
    ColorDodge,
    Overlay,
    SoftLight,
    HardLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl BlendMode {
    /// In the order of a menu: darker, lighter, more contrast, inverted, parts of a color.
    pub const ALL: [(Self, &str); 18] = [
        (Self::Normal, "Normal"),
        (Self::Darken, "Darken"),
        (Self::Multiply, "Multiply"),
        (Self::LinearBurn, "Linear burn"),
        (Self::ColorBurn, "Color burn"),
        (Self::Lighten, "Lighten"),
        (Self::Screen, "Screen"),
        (Self::LinearDodge, "Linear dodge"),
        (Self::ColorDodge, "Color dodge"),
        (Self::Overlay, "Overlay"),
        (Self::SoftLight, "Soft light"),
        (Self::HardLight, "Hard light"),
        (Self::Difference, "Difference"),
        (Self::Exclusion, "Exclusion"),
        (Self::Hue, "Hue"),
        (Self::Saturation, "Saturation"),
        (Self::Color, "Color"),
        (Self::Luminosity, "Luminosity"),
    ];

    pub fn is_normal(&self) -> bool {
        *self == Self::Normal
    }
}
