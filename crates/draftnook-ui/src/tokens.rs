//! Design tokens: named colors and sizes.
//!
//! Primitive tokens name raw values and are private to this file. Semantic tokens name
//! a purpose. Widgets can only reach the semantic ones, so a new theme is one more table.

use egui::Color32;

mod primitive {
    use egui::Color32;

    pub const GRAPHITE_900: Color32 = Color32::from_rgb(0x1B, 0x1A, 0x18);
    pub const GRAPHITE_800: Color32 = Color32::from_rgb(0x24, 0x23, 0x21);
    pub const GRAPHITE_700: Color32 = Color32::from_rgb(0x30, 0x2E, 0x2B);
    pub const GRAPHITE_600: Color32 = Color32::from_rgb(0x39, 0x36, 0x32);
    pub const GRAPHITE_400: Color32 = Color32::from_rgb(0x7E, 0x7A, 0x73);
    pub const SAND_400: Color32 = Color32::from_rgb(0xA8, 0xA4, 0x9C);
    pub const SAND_200: Color32 = Color32::from_rgb(0xE4, 0xE2, 0xDD);
    pub const SAND_50: Color32 = Color32::from_rgb(0xF2, 0xF0, 0xEC);
    pub const AMBER_300: Color32 = Color32::from_rgb(0xFF, 0xBD, 0x66);
    pub const AMBER_400: Color32 = Color32::from_rgb(0xF2, 0xA3, 0x3A);
    pub const AMBER_700: Color32 = Color32::from_rgb(0xAD, 0x4F, 0x08);
    pub const VIOLET_700: Color32 = Color32::from_rgb(0x6D, 0x28, 0xD9);
    pub const PINK_700: Color32 = Color32::from_rgb(0xBE, 0x18, 0x5D);
    pub const RED_400: Color32 = Color32::from_rgb(0xF4, 0x7C, 0x6C);
    pub const GREEN_400: Color32 = Color32::from_rgb(0x6C, 0xC0, 0x8B);
}

/// Colors by purpose. Widgets use these, never a raw color.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Behind panels.
    pub surface_app: Color32,
    /// Side panels, toolbar and menus.
    pub surface_panel: Color32,
    /// Inputs and segmented controls.
    pub surface_field: Color32,
    /// Dividers.
    pub border_subtle: Color32,
    /// Control outlines that must be visible.
    pub border_strong: Color32,
    /// Text and active icons.
    pub text_primary: Color32,
    /// Labels and inactive icons.
    pub text_muted: Color32,
    /// Active tool, primary action and focus ring.
    pub accent: Color32,
    /// The accent while the pointer is over it.
    pub accent_hover: Color32,
    /// Text on the accent.
    pub text_on_accent: Color32,
    /// Default page background.
    pub canvas_background: Color32,
    /// Selection, handles and size label.
    pub canvas_selection: Color32,
    /// Names of frames.
    pub canvas_text: Color32,
    /// Components and instances.
    pub canvas_component: Color32,
    /// Lines that show how layers line up, and distances.
    pub canvas_guide: Color32,
    /// Errors and destructive actions, always together with text or an icon.
    pub status_danger: Color32,
    /// Success, always together with text or an icon.
    pub status_success: Color32,
}

pub const DARK: Theme = Theme {
    surface_app: primitive::GRAPHITE_900,
    surface_panel: primitive::GRAPHITE_800,
    surface_field: primitive::GRAPHITE_700,
    border_subtle: primitive::GRAPHITE_600,
    border_strong: primitive::GRAPHITE_400,
    text_primary: primitive::SAND_50,
    text_muted: primitive::SAND_400,
    accent: primitive::AMBER_400,
    accent_hover: primitive::AMBER_300,
    text_on_accent: primitive::GRAPHITE_900,
    canvas_background: primitive::SAND_200,
    canvas_selection: primitive::AMBER_700,
    canvas_text: primitive::GRAPHITE_600,
    canvas_component: primitive::VIOLET_700,
    canvas_guide: primitive::PINK_700,
    status_danger: primitive::RED_400,
    status_success: primitive::GREEN_400,
};

/// Distances between and inside controls, in points.
pub mod space {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
}

/// Corner radii, in points.
pub mod radius {
    pub const CONTROL: u8 = 4;
    pub const MENU: u8 = 8;
    pub const TOOLBAR: u8 = 12;
}

/// Heights of controls, in points.
pub mod height {
    pub const CONTROL: f32 = 28.0;
    pub const TOOLBAR_CONTROL: f32 = 40.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contrast ratio as defined by WCAG 2: from 1 (equal) to 21 (black on white).
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |color: Color32| {
            let [red, green, blue, _] = egui::Rgba::from(color).to_array();
            0.2126 * red + 0.7152 * green + 0.0722 * blue
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn contrast_of_black_and_white_is_21() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
    }

    fn selected_row() -> Color32 {
        DARK.surface_panel.blend(DARK.accent.gamma_multiply(0.25))
    }

    #[test]
    fn text_is_readable() {
        // The accent is transparent there, see `list.rs` and `style.rs`.
        let selected_text = DARK.surface_field.blend(DARK.accent.gamma_multiply(0.35));
        let pairs = [
            ("primary on panel", DARK.text_primary, DARK.surface_panel),
            ("primary on field", DARK.text_primary, DARK.surface_field),
            ("primary pressed", DARK.text_primary, DARK.border_subtle),
            ("muted on app", DARK.text_muted, DARK.surface_app),
            ("muted on panel", DARK.text_muted, DARK.surface_panel),
            ("muted on field", DARK.text_muted, DARK.surface_field),
            ("on accent", DARK.text_on_accent, DARK.accent),
            ("on accent hover", DARK.text_on_accent, DARK.accent_hover),
            ("name on canvas", DARK.canvas_text, DARK.canvas_background),
            (
                "component on canvas",
                DARK.canvas_component,
                DARK.canvas_background,
            ),
            ("size", DARK.text_primary, DARK.canvas_selection),
            ("component size", DARK.text_primary, DARK.canvas_component),
            ("danger on panel", DARK.status_danger, DARK.surface_panel),
            ("danger on field", DARK.status_danger, DARK.surface_field),
            ("success on panel", DARK.status_success, DARK.surface_panel),
            ("primary on selected row", DARK.text_primary, selected_row()),
            ("selected text", DARK.text_primary, selected_text),
            ("distance", DARK.text_primary, DARK.canvas_guide),
        ];
        for (name, text, background) in pairs {
            let ratio = contrast(text, background);
            assert!(ratio >= 4.5, "{name}: {ratio:.2} is below 4.5");
        }
    }

    #[test]
    fn outlines_are_visible() {
        let pairs = [
            ("control", DARK.border_strong, DARK.surface_panel),
            ("control on field", DARK.border_strong, DARK.surface_field),
            ("focus", DARK.accent, DARK.surface_panel),
            ("selection", DARK.canvas_selection, DARK.canvas_background),
            ("component", DARK.canvas_component, DARK.canvas_background),
            ("guide", DARK.canvas_guide, DARK.canvas_background),
            ("icon on selected row", DARK.text_muted, selected_row()),
        ];
        for (name, line, background) in pairs {
            let ratio = contrast(line, background);
            assert!(ratio >= 3.0, "{name}: {ratio:.2} is below 3");
        }
    }
}
