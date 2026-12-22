//! Checkbox and toggle: on, off, or mixed.
//!
//! The state is an `Option<bool>`. `None` means mixed: several layers are selected and
//! they differ. A click turns mixed into on.

use egui::accesskit::Toggled;
use egui::{
    Align2, Color32, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};

use crate::fonts::{self, Icon};
use crate::paint;
use crate::tokens::{Theme, height, radius, space};

const BOX_SIZE: f32 = 16.0;
const TRACK_WIDTH: f32 = 28.0;

/// For choices that belong to a form or a list. Returns whether the state changed.
pub fn checkbox(ui: &mut Ui, theme: &Theme, label: &str, state: &mut Option<bool>) -> bool {
    let (area, response) = row(ui, theme, label, state, Role::CheckBox, BOX_SIZE);
    let (fill, outline) = colors(theme, *state, &response);
    let outline = Stroke::new(1.0, outline);
    ui.painter()
        .rect(area, radius::CONTROL, fill, outline, StrokeKind::Inside);
    let icon = match state {
        Some(true) => Some(Icon::Check),
        Some(false) => None,
        None => Some(Icon::Minus),
    };
    if let Some(icon) = icon {
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            char::from(icon),
            fonts::icon_font(fonts::size::BODY),
            theme.text_on_accent,
        );
    }
    response.clicked()
}

/// For settings that take effect at once. Returns whether the state changed.
pub fn toggle(ui: &mut Ui, theme: &Theme, label: &str, state: &mut Option<bool>) -> bool {
    let (area, response) = row(ui, theme, label, state, Role::Switch, TRACK_WIDTH);
    let (fill, outline) = colors(theme, *state, &response);
    let outline = Stroke::new(1.0, outline);
    let round = area.height() / 2.0;
    ui.painter()
        .rect(area, round, fill, outline, StrokeKind::Inside);
    let (knob_x, knob_color) = match state {
        Some(true) => (area.right() - round, theme.text_on_accent),
        Some(false) => (area.left() + round, theme.text_primary),
        None => (area.center().x, theme.text_on_accent),
    };
    let center = egui::pos2(knob_x, area.center().y);
    ui.painter()
        .circle_filled(center, round - space::XS, knob_color);
    response.clicked()
}

/// Handles everything but the box or track itself, for which it returns the area.
fn row(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    state: &mut Option<bool>,
    role: Role,
    width: f32,
) -> (Rect, Response) {
    let font = fonts::regular(fonts::size::BODY);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme.text_primary);
    let size = vec2(
        width + space::S + text.size().x + space::XS,
        height::CONTROL,
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *state = Some(*state != Some(true));
    }

    let enabled = ui.is_enabled();
    let on = *state == Some(true);
    response.widget_info(|| WidgetInfo::selected(role, enabled, on, label));
    if state.is_none() {
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_toggled(Toggled::Mixed));
    }

    let area = Rect::from_center_size(
        rect.left_center() + vec2(width / 2.0, 0.0),
        vec2(width, BOX_SIZE),
    );
    let text_position = egui::pos2(
        area.right() + space::S,
        rect.center().y - text.size().y / 2.0,
    );
    ui.painter().galley(text_position, text, theme.text_primary);
    paint::focus_ring(ui, theme, rect, response.has_focus());
    (area, response)
}

fn colors(theme: &Theme, state: Option<bool>, response: &Response) -> (Color32, Color32) {
    match (state, response.hovered()) {
        (Some(false), false) => (theme.surface_field, theme.border_strong),
        (Some(false), true) => (theme.surface_field, theme.text_primary),
        (_, false) => (theme.accent, theme.accent),
        (_, true) => (theme.accent_hover, theme.accent_hover),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::Key;

    #[test]
    fn mixed_turns_on_and_then_off() {
        for widget in [checkbox, toggle] {
            let mut state = None;
            let mut seen = vec![];
            let mut screen = Screen::new();
            for key in [Key::Tab, Key::Space, Key::Space, Key::Space] {
                screen.press(key, |ui| {
                    if widget(ui, &DARK, "Clip content", &mut state) {
                        seen.push(state);
                    }
                });
            }
            assert_eq!(seen, [Some(true), Some(false), Some(true)]);
        }
    }
}
