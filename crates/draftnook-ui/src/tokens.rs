//! Design tokens: named colors and sizes.
//!
//! Primitive tokens name raw values and are private to this file. Semantic tokens name
//! a purpose. Widgets can only reach the semantic ones, so a new theme is one more table.

use egui::{Color32, Rgba, Shadow};

mod primitive {
    use egui::Color32;

    pub const WHITE: Color32 = Color32::WHITE;
    pub const PAPER_50: Color32 = Color32::from_rgb(0xFA, 0xF8, 0xF5);
    pub const PAPER_100: Color32 = Color32::from_rgb(0xEF, 0xEC, 0xE6);
    pub const PAPER_200: Color32 = Color32::from_rgb(0xEA, 0xE7, 0xE1);
    pub const PAPER_300: Color32 = Color32::from_rgb(0xE0, 0xDB, 0xD1);
    pub const PAPER_400: Color32 = Color32::from_rgb(0xDF, 0xDA, 0xD1);
    pub const STONE_400: Color32 = Color32::from_rgb(0x85, 0x7F, 0x75);
    pub const STONE_600: Color32 = Color32::from_rgb(0x62, 0x5C, 0x53);
    pub const STONE_700: Color32 = Color32::from_rgb(0x4F, 0x4A, 0x43);
    pub const STONE_900: Color32 = Color32::from_rgb(0x1F, 0x1D, 0x1A);
    pub const GRAPHITE_950: Color32 = Color32::from_rgb(0x15, 0x14, 0x12);
    pub const GRAPHITE_900: Color32 = Color32::from_rgb(0x1B, 0x1A, 0x18);
    pub const GRAPHITE_800: Color32 = Color32::from_rgb(0x24, 0x23, 0x21);
    pub const GRAPHITE_700: Color32 = Color32::from_rgb(0x30, 0x2E, 0x2B);
    pub const GRAPHITE_600: Color32 = Color32::from_rgb(0x39, 0x36, 0x32);
    pub const GRAPHITE_500: Color32 = Color32::from_rgb(0x40, 0x3C, 0x37);
    pub const GRAPHITE_400: Color32 = Color32::from_rgb(0x7E, 0x7A, 0x73);
    pub const SAND_400: Color32 = Color32::from_rgb(0xA8, 0xA4, 0x9C);
    pub const SAND_200: Color32 = Color32::from_rgb(0xE4, 0xE2, 0xDD);
    pub const SAND_50: Color32 = Color32::from_rgb(0xF2, 0xF0, 0xEC);
    pub const AMBER_300: Color32 = Color32::from_rgb(0xFF, 0xBD, 0x66);
    pub const AMBER_400: Color32 = Color32::from_rgb(0xF2, 0xA3, 0x3A);
    pub const AMBER_700: Color32 = Color32::from_rgb(0xAD, 0x4F, 0x08);
    pub const TEAL_300: Color32 = Color32::from_rgb(0x4D, 0xB6, 0xA6);
    pub const TEAL_700: Color32 = Color32::from_rgb(0x0B, 0x66, 0x5F);
    pub const TEAL_950: Color32 = Color32::from_rgb(0x10, 0x20, 0x1D);
    pub const VIOLET_300: Color32 = Color32::from_rgb(0xB7, 0x94, 0xF6);
    pub const VIOLET_700: Color32 = Color32::from_rgb(0x6D, 0x28, 0xD9);
    pub const PINK_700: Color32 = Color32::from_rgb(0xBE, 0x18, 0x5D);
    pub const RED_400: Color32 = Color32::from_rgb(0xF4, 0x7C, 0x6C);
    pub const RED_700: Color32 = Color32::from_rgb(0xB4, 0x23, 0x18);
    pub const GREEN_400: Color32 = Color32::from_rgb(0x6C, 0xC0, 0x8B);
    pub const GREEN_700: Color32 = Color32::from_rgb(0x1E, 0x7A, 0x45);
    pub const BLACK_40: Color32 = Color32::from_black_alpha(0x66);
    /// `#3A2F1F` with 18%. egui wants the parts multiplied with it.
    pub const UMBER_18: Color32 = Color32::from_rgba_premultiplied(0x0A, 0x08, 0x06, 0x2E);
}

/// Colors by purpose. Widgets use these, never a raw color.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Which of egui's own styles fits, for the few things that we do not color.
    pub is_dark: bool,
    /// Behind panels.
    pub surface_app: Color32,
    /// Side panels, toolbar and menus.
    pub surface_panel: Color32,
    /// Inputs and segmented controls.
    pub surface_field: Color32,
    /// Rows and parts that are chosen.
    pub surface_selected: Color32,
    /// Dividers.
    pub border_subtle: Color32,
    /// Control outlines that must be visible.
    pub border_strong: Color32,
    /// Text and active icons.
    pub text_primary: Color32,
    /// Labels and inactive icons.
    pub text_muted: Color32,
    /// The area of the active tool and of the primary action. Too light for a line.
    pub accent: Color32,
    /// The accent while the pointer is over it.
    pub accent_hover: Color32,
    /// The accent as a line or a small sign, such as the focus ring.
    pub accent_line: Color32,
    /// Text on the accent.
    pub text_on_accent: Color32,
    /// Behind a page that is transparent.
    pub canvas_background: Color32,
    /// Selection, handles and size label.
    pub canvas_selection: Color32,
    /// Text on `canvas_selection` and on `canvas_component`.
    pub canvas_on_selection: Color32,
    /// The inside of handles, and text on `canvas_guide`.
    pub canvas_handle: Color32,
    /// Names of frames.
    pub canvas_text: Color32,
    /// Components and instances.
    pub canvas_component: Color32,
    /// Lines that show how layers line up, and distances.
    pub canvas_guide: Color32,
    /// Behind small pictures of layers. They are made for a light page in both themes.
    pub preview_background: Color32,
    /// Below everything that floats over the canvas.
    pub shadow_float: Color32,
    /// Errors and destructive actions, always together with text or an icon.
    pub status_danger: Color32,
    /// Success, always together with text or an icon.
    pub status_success: Color32,
}

pub const DARK: Theme = Theme {
    is_dark: true,
    surface_app: primitive::GRAPHITE_900,
    surface_panel: primitive::GRAPHITE_800,
    surface_field: primitive::GRAPHITE_700,
    surface_selected: primitive::GRAPHITE_500,
    border_subtle: primitive::GRAPHITE_600,
    border_strong: primitive::GRAPHITE_400,
    text_primary: primitive::SAND_50,
    text_muted: primitive::SAND_400,
    accent: primitive::AMBER_400,
    accent_hover: primitive::AMBER_300,
    accent_line: primitive::AMBER_400,
    text_on_accent: primitive::GRAPHITE_900,
    canvas_background: primitive::GRAPHITE_950,
    canvas_selection: primitive::TEAL_300,
    canvas_on_selection: primitive::TEAL_950,
    canvas_handle: primitive::WHITE,
    canvas_text: primitive::SAND_400,
    canvas_component: primitive::VIOLET_300,
    canvas_guide: primitive::PINK_700,
    preview_background: primitive::SAND_200,
    shadow_float: primitive::BLACK_40,
    status_danger: primitive::RED_400,
    status_success: primitive::GREEN_400,
};

pub const LIGHT: Theme = Theme {
    is_dark: false,
    surface_app: primitive::PAPER_200,
    surface_panel: primitive::PAPER_50,
    surface_field: primitive::PAPER_100,
    surface_selected: primitive::PAPER_300,
    border_subtle: primitive::PAPER_400,
    border_strong: primitive::STONE_400,
    text_primary: primitive::STONE_900,
    text_muted: primitive::STONE_600,
    accent: primitive::AMBER_400,
    accent_hover: primitive::AMBER_300,
    accent_line: primitive::AMBER_700,
    text_on_accent: primitive::GRAPHITE_900,
    canvas_background: primitive::SAND_200,
    canvas_selection: primitive::TEAL_700,
    canvas_on_selection: primitive::WHITE,
    canvas_handle: primitive::WHITE,
    canvas_text: primitive::STONE_700,
    canvas_component: primitive::VIOLET_700,
    canvas_guide: primitive::PINK_700,
    preview_background: primitive::SAND_200,
    shadow_float: primitive::UMBER_18,
    status_danger: primitive::RED_700,
    status_success: primitive::GREEN_700,
};

impl Theme {
    /// For controls directly on `surface_app`. Their usual area would be nearly invisible
    /// there in the light theme.
    pub fn on_app(&self) -> Theme {
        Theme {
            surface_field: self.surface_panel,
            ..self.clone()
        }
    }

    /// For everything that floats: menus, dialogs and the toolbar.
    pub fn shadow(&self) -> Shadow {
        Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: self.shadow_float,
        }
    }
}

/// Contrast ratio as defined by WCAG 2: from 1 (equal) to 21 (black on white).
fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |color: Color32| {
        let [red, green, blue, _] = Rgba::from(color).to_array();
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The theme whose marks are visible best on this color. A page keeps its color in both
/// themes, so the marks follow the page and not the theme of the window.
pub fn for_canvas(color: Color32) -> &'static Theme {
    let weakest = |theme: &Theme| {
        let marks = [
            theme.canvas_selection,
            theme.canvas_component,
            theme.canvas_text,
        ];
        marks
            .into_iter()
            .map(|mark| contrast(mark, color))
            .fold(f32::INFINITY, f32::min)
    };
    match weakest(&DARK) > weakest(&LIGHT) {
        true => &DARK,
        false => &LIGHT,
    }
}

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
    /// Small parts of a control, such as the box of a checkbox.
    pub const SMALL: u8 = 4;
    pub const CONTROL: u8 = 6;
    pub const MENU: u8 = 8;
    pub const CARD: u8 = 10;
    pub const TOOLBAR: u8 = 14;
}

/// Heights of controls, in points.
pub mod height {
    pub const CONTROL: f32 = 28.0;
    pub const LARGE_BUTTON: f32 = 32.0;
    pub const TOOLBAR_CONTROL: f32 = 36.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_of_black_and_white_is_21() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
    }

    #[test]
    fn marks_fit_the_page() {
        let pages = [
            (Color32::WHITE, false),
            (primitive::SAND_200, false),
            (primitive::GRAPHITE_950, true),
            (Color32::BLACK, true),
        ];
        for (page, is_dark) in pages {
            assert_eq!(for_canvas(page).is_dark, is_dark, "{page:?}");
        }
    }

    #[test]
    fn text_is_readable() {
        for theme in [DARK, LIGHT] {
            // The accent is transparent there, see `style.rs`.
            let selected_text = theme.surface_field.blend(theme.accent.gamma_multiply(0.35));
            let pairs = [
                ("primary on panel", theme.text_primary, theme.surface_panel),
                ("primary on field", theme.text_primary, theme.surface_field),
                ("primary pressed", theme.text_primary, theme.border_subtle),
                ("chosen", theme.text_primary, theme.surface_selected),
                ("variable", theme.canvas_selection, theme.surface_field),
                ("muted in a menu", theme.text_muted, theme.border_subtle),
                ("muted on app", theme.text_muted, theme.surface_app),
                ("muted on panel", theme.text_muted, theme.surface_panel),
                ("muted on field", theme.text_muted, theme.surface_field),
                ("on accent", theme.text_on_accent, theme.accent),
                ("on accent hover", theme.text_on_accent, theme.accent_hover),
                ("name", theme.canvas_text, theme.canvas_background),
                ("component", theme.canvas_component, theme.canvas_background),
                ("size", theme.canvas_on_selection, theme.canvas_selection),
                (
                    "track, hovered",
                    theme.canvas_on_selection,
                    theme.canvas_text,
                ),
                (
                    "component size",
                    theme.canvas_on_selection,
                    theme.canvas_component,
                ),
                ("danger on panel", theme.status_danger, theme.surface_panel),
                ("danger on field", theme.status_danger, theme.surface_field),
                ("danger pressed", theme.status_danger, theme.border_subtle),
                ("success", theme.status_success, theme.surface_panel),
                ("selected text", theme.text_primary, selected_text),
                ("distance", theme.canvas_handle, theme.canvas_guide),
            ];
            for (name, text, background) in pairs {
                let (ratio, is_dark) = (contrast(text, background), theme.is_dark);
                assert!(
                    ratio >= 4.5,
                    "{name}, dark {is_dark}: {ratio:.2} is below 4.5"
                );
            }
        }
    }

    #[test]
    fn outlines_are_visible() {
        for theme in [DARK, LIGHT] {
            let pairs = [
                ("control", theme.border_strong, theme.surface_panel),
                ("control on field", theme.border_strong, theme.surface_field),
                ("line on app", theme.accent_line, theme.surface_app),
                ("line on panel", theme.accent_line, theme.surface_panel),
                ("line on field", theme.accent_line, theme.surface_field),
                ("line on chosen", theme.accent_line, theme.surface_selected),
                ("icon on chosen", theme.text_muted, theme.surface_selected),
                (
                    "component icon",
                    theme.canvas_component,
                    theme.surface_panel,
                ),
                ("on field", theme.canvas_component, theme.surface_field),
                ("chosen", theme.canvas_component, theme.surface_selected),
                ("selection", theme.canvas_selection, theme.canvas_background),
                ("component", theme.canvas_component, theme.canvas_background),
                ("guide", theme.canvas_guide, theme.canvas_background),
            ];
            for (name, line, background) in pairs {
                let (ratio, is_dark) = (contrast(line, background), theme.is_dark);
                assert!(
                    ratio >= 3.0,
                    "{name}, dark {is_dark}: {ratio:.2} is below 3"
                );
            }
        }
    }
}
