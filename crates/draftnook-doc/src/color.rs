/// A color in sRGB. Each part goes from 0 to 1, and alpha 0 is fully transparent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

impl Color {
    /// An opaque color from its hex notation: `Color::hex(0xF2A33A)`.
    pub const fn hex(rgb: u32) -> Self {
        let [_, red, green, blue] = rgb.to_be_bytes();
        Self {
            red: red as f32 / 255.0,
            green: green as f32 / 255.0,
            blue: blue as f32 / 255.0,
            alpha: 1.0,
        }
    }

    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }

    pub(crate) fn is_finite(self) -> bool {
        let parts = [self.red, self.green, self.blue, self.alpha];
        parts.iter().all(|part| part.is_finite())
    }
}
