//! Named values: a row in a list of them, and a chip in place of a field.

use egui::{Align2, Color32, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use crate::color::Rgba;
use crate::color_picker::swatch;
use crate::fonts::{self, Icon};
use crate::gradient_bar::ColorStop;
use crate::tokens::{Theme, height, space};
use crate::{list, paint};

const SWATCH: f32 = 16.0;
const MIN_NAME_WIDTH: f32 = 40.0;

/// A name with its value on the right, or with a color on the left.
pub struct ValueRow<'a> {
    pub name: &'a str,
    pub color: Option<Rgba>,
    pub value: &'a str,
    pub selected: bool,
}

pub fn value_row(ui: &mut Ui, theme: &Theme, row: &ValueRow) -> Response {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response
        .widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, row.selected, row.name));
    list::background(ui, theme, rect, response.hovered(), row.selected);
    paint::ring(ui, theme, rect.shrink(3.0), response.has_focus());
    let mut area = rect.shrink2(vec2(space::S, 0.0));
    if let Some(color) = row.color {
        let center = pos2(area.left() + SWATCH / 2.0, area.center().y);
        let place = Rect::from_center_size(center, vec2(SWATCH, SWATCH));
        swatch(ui, theme, place, &[ColorStop { offset: 0.0, color }]);
        area.min.x += SWATCH + space::S;
    }
    if !row.value.is_empty() {
        let value = ui.painter().text(
            area.right_center(),
            Align2::RIGHT_CENTER,
            row.value,
            fonts::regular(fonts::size::LABEL),
            // Muted text would be too weak on the color of a selected row.
            match row.selected {
                true => theme.text_primary,
                false => theme.text_muted,
            },
        );
        area.max.x = (value.left() - space::S).max(area.left());
    }
    let font = fonts::row(row.selected);
    list::draw_with_font(ui, area, row.name, font, theme.text_primary);
    response
}

/// What gives the field its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipKind {
    Variable,
    Style,
}

pub struct ChipResponse {
    pub response: Response,
    /// Whether the small button on the right was clicked.
    pub removed: bool,
}

/// Stands for a field whose value has a name. `label` says what the value is for and may
/// be empty. The icon on the right turns into the button that brings the field back.
pub fn chip(ui: &mut Ui, theme: &Theme, label: &str, name: &str, kind: ChipKind) -> ChipResponse {
    let (icon, action) = match kind {
        ChipKind::Variable => (Icon::Variable, "Detach variable"),
        ChipKind::Style => (Icon::SwatchBook, "Detach style"),
    };
    // Always from the theme of the window, although the canvas has the same color.
    let name_color = theme.canvas_selection;
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    let text = format!("{label} {name}");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text.trim()));
    paint::control(ui, theme, &response, theme.surface_field);
    let mut area = rect.shrink2(vec2(space::S, 0.0));
    if !label.is_empty() {
        let font = fonts::regular(fonts::size::LABEL);
        let color = theme.text_muted;
        let text = ui.painter().layout_no_wrap(label.to_owned(), font, color);
        let width = text.size().x + space::S;
        // In a narrow field, the name is more important. The tooltip shows both.
        if area.width() - width - height::CONTROL > MIN_NAME_WIDTH {
            let place = area.left_center() - vec2(0.0, text.size().y / 2.0);
            ui.painter().galley(place, text, color);
            area.min.x += width;
        }
    }
    let button = right_end(rect);
    area.max.x = button.left();
    list::draw_text_in(ui, area, name, name_color);
    let remove = ui.interact(button, response.id.with("remove"), Sense::click());
    if ui.rect_contains_pointer(rect) || remove.has_focus() {
        inner_button(ui, theme, &remove, Icon::Unlink, action);
    } else {
        // Screen readers also find the button while nobody can see it.
        remove.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, action));
        paint::icon(ui, button.center(), icon, fonts::size::BODY, name_color);
    }
    ChipResponse {
        response: response.on_hover_text(format!("{label} {name}").trim()),
        removed: remove.on_hover_text(action).clicked(),
    }
}

/// A button on the right end of a field that is already drawn. To keep the field calm, it
/// is only visible while the pointer is over the field, or with the keyboard focus.
pub fn field_button(ui: &Ui, theme: &Theme, field: Rect, icon: Icon, name: &str) -> Response {
    let id = ui.scope_id().with(name);
    let button = right_end(field);
    let response = ui.interact(button, id, Sense::click());
    // Screen readers also find it while nobody can see it.
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    if ui.rect_contains_pointer(field) || response.has_focus() {
        paint::frame(
            ui,
            button.shrink(1.0),
            theme.surface_field,
            Color32::TRANSPARENT,
        );
        inner_button(ui, theme, &response, icon, name);
    }
    response.on_hover_text(name)
}

fn right_end(field: Rect) -> Rect {
    let mut button = field;
    button.min.x = field.right() - height::CONTROL;
    button
}

fn inner_button(ui: &Ui, theme: &Theme, response: &Response, icon: Icon, name: &str) {
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    paint::ring(ui, theme, response.rect.shrink(3.0), response.has_focus());
    let color = match response.hovered() {
        true => theme.text_primary,
        false => theme.text_muted,
    };
    paint::icon(ui, response.rect.center(), icon, fonts::size::BODY, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::Key;

    #[test]
    fn the_keyboard_reaches_the_hidden_button() {
        let mut removed = 0;
        let mut show = |ui: &mut Ui| {
            let chip = chip(ui, &DARK, "Gap", "space/m", ChipKind::Variable);
            removed += usize::from(chip.removed);
        };
        let mut screen = Screen::new();
        for key in [Key::Tab, Key::Tab, Key::Enter] {
            screen.press(key, &mut show);
        }
        assert_eq!(removed, 1);
    }
}
