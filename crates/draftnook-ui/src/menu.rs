//! A button that opens a list of actions.

use egui::{Align2, Color32, Response, Role, Sense, Ui, WidgetInfo, vec2};

use crate::fonts::{self, Icon};
use crate::tokens::{Theme, height, space};
use crate::{list, paint};

const MENU_WIDTH: f32 = 200.0;
pub const ARROW_WIDTH: f32 = 20.0;

pub struct MenuItem<'a, T> {
    pub action: T,
    pub label: &'a str,
    /// Shown on the right. The menu only shows it and does not react to the keys.
    pub shortcut: &'a str,
}

/// Returns the action that was chosen. `name` is what screen readers say in addition
/// to the visible `label`.
pub fn menu_button<T: Copy>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    label: &str,
    items: &[MenuItem<T>],
) -> Option<T> {
    let font = fonts::regular(fonts::size::BODY);
    let text_width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme.text_primary)
        .size()
        .x;
    let width = space::S + text_width + space::XS + fonts::size::ICON + space::S;
    let width = width.min(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(vec2(width, height::CONTROL), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, format!("{name}: {label}")));
    paint::control(ui, theme, &response, theme.surface_field);
    let area = rect.shrink2(vec2(space::S, 0.0));
    list::draw_text(ui, area, label, theme.text_primary);
    list::draw_icon(ui, area, Icon::ChevronDown, theme.text_muted);

    open(ui, theme, &response, items)
}

/// A narrow button with only an arrow, for more choices next to another button.
pub fn arrow_menu<T: Copy>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    height: f32,
    items: &[MenuItem<T>],
) -> Option<T> {
    let (rect, response) = ui.allocate_exact_size(vec2(ARROW_WIDTH, height), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    paint::control(ui, theme, &response, Color32::TRANSPARENT);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        char::from(Icon::ChevronDown),
        fonts::icon_font(fonts::size::BODY),
        theme.text_muted,
    );
    open(ui, theme, &response, items)
}

fn open<T: Copy>(ui: &Ui, theme: &Theme, button: &Response, items: &[MenuItem<T>]) -> Option<T> {
    let chosen = list::popup(ui, button, MENU_WIDTH, items.len(), 0, |ui, index| {
        let item = &items[index];
        let (area, response) = list::row(ui, theme, Role::MenuItem, item.label, false);
        ui.painter().text(
            area.right_center(),
            Align2::RIGHT_CENTER,
            item.shortcut,
            fonts::regular(fonts::size::LABEL),
            theme.text_muted,
        );
        response
    });
    chosen.map(|index| items[index].action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::Key;

    #[test]
    fn returns_the_chosen_action_once() {
        let mut chosen = vec![];
        let mut screen = Screen::new();
        for key in [Key::Tab, Key::Enter, Key::ArrowDown, Key::Enter] {
            screen.press(key, |ui| {
                let item = |action, label| MenuItem {
                    action,
                    label,
                    shortcut: "",
                };
                let items = [item('a', "First"), item('b', "Second")];
                chosen.extend(menu_button(ui, &DARK, "Zoom", "100%", &items));
            });
        }
        assert_eq!(chosen, ['b']);
    }
}
