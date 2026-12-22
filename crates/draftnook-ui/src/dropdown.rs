//! A dropdown: one choice from a list that opens on demand.

use egui::{Align2, Color32, Key, Popup, Rect, Response, Role, Sense, Ui, WidgetInfo, vec2};

use crate::fonts::{self, Icon};
use crate::paint;
use crate::tokens::{Theme, height, space};

/// Shows the chosen option and opens a list of all of them. Returns whether the value
/// changed. `None` is shown as "Mixed". `name` is what screen readers say.
pub fn dropdown<T: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    value: &mut Option<T>,
    options: &[(T, &str)],
) -> bool {
    let selected = options
        .iter()
        .position(|(option, _)| Some(*option) == *value);
    let (label, label_color) = match selected {
        Some(index) => (options[index].1, theme.text_primary),
        None => ("Mixed", theme.text_muted),
    };

    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response
        .widget_info(|| WidgetInfo::labeled(Role::ComboBox, enabled, format!("{name}: {label}")));
    paint::control(ui, theme, &response, theme.surface_field);
    let area = rect.shrink2(vec2(space::S, 0.0));
    draw_text(ui, area, label, label_color);
    draw_icon(ui, area, Icon::ChevronDown, theme.text_muted);

    let was_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let mut chosen = None;
    Popup::menu(&response)
        .width(rect.width())
        .gap(space::XS)
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, (_, label)) in options.iter().enumerate() {
                let is_selected = selected == Some(index);
                let item = list_item(ui, theme, label, is_selected);
                // egui moves through the list with the arrow keys once an item has focus.
                if !was_open && (is_selected || (selected.is_none() && index == 0)) {
                    item.request_focus();
                }
                if item.clicked() {
                    chosen = Some(index);
                    ui.close();
                }
            }
        });

    let escaped = was_open && ui.input(|input| input.key_pressed(Key::Escape));
    if chosen.is_some() || escaped {
        response.request_focus();
    }
    match chosen {
        Some(index) if chosen != selected => {
            *value = Some(options[index].0);
            true
        }
        _ => false,
    }
}

fn list_item(ui: &mut Ui, theme: &Theme, label: &str, selected: bool) -> Response {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, selected, label));
    let fill = if response.hovered() {
        theme.surface_field
    } else {
        Color32::TRANSPARENT
    };
    paint::frame(ui, rect, fill, Color32::TRANSPARENT);
    paint::focus_ring(ui, theme, rect.shrink(3.0), response.has_focus());
    let area = rect.shrink2(vec2(space::S, 0.0));
    draw_text(ui, area, label, theme.text_primary);
    if selected {
        draw_icon(ui, area, Icon::Check, theme.accent);
    }
    response
}

/// Draws a label on the left and cuts it off before the icon on the right.
fn draw_text(ui: &Ui, area: Rect, text: &str, color: Color32) {
    let mut visible = area;
    visible.max.x -= fonts::size::ICON + space::XS;
    let font = fonts::regular(fonts::size::BODY);
    ui.painter()
        .with_clip_rect(visible.intersect(ui.clip_rect()))
        .text(area.left_center(), Align2::LEFT_CENTER, text, font, color);
}

fn draw_icon(ui: &Ui, area: Rect, icon: Icon, color: Color32) {
    ui.painter().text(
        area.right_center(),
        Align2::RIGHT_CENTER,
        char::from(icon),
        fonts::icon_font(fonts::size::ICON),
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::pos2;

    const OPTIONS: [(u8, &str); 3] = [(1, "One"), (2, "Two"), (3, "Three")];

    /// Presses the keys, and returns the value and how often it changed.
    fn press(start: Option<u8>, keys: &[Key]) -> (Option<u8>, u32) {
        let mut value = start;
        let mut changes = 0;
        let mut show = |ui: &mut Ui| {
            changes += u32::from(dropdown(ui, &DARK, "Number", &mut value, &OPTIONS));
        };
        let mut screen = Screen::new();
        for key in keys {
            screen.press(*key, &mut show);
        }
        (value, changes)
    }

    #[test]
    fn works_with_the_keyboard() {
        use Key::{ArrowDown, ArrowUp, Enter, Escape, Tab};
        assert_eq!(
            press(Some(2), &[Tab, Enter, ArrowDown, Enter]),
            (Some(3), 1)
        );
        assert_eq!(press(Some(2), &[Tab, Enter, ArrowUp, Enter]), (Some(1), 1));
        assert_eq!(press(Some(2), &[Tab, Enter, Enter]), (Some(2), 0));
        assert_eq!(press(None, &[Tab, Enter, Enter]), (Some(1), 1));
        assert_eq!(
            press(Some(2), &[Tab, Enter, ArrowDown, Escape]),
            (Some(2), 0)
        );
        // After Esc the dropdown has the focus again, so Enter opens it.
        let again = [Tab, Enter, Escape, Enter, ArrowDown, Enter];
        assert_eq!(press(Some(2), &again), (Some(3), 1));
    }

    #[test]
    fn works_with_the_mouse() {
        let mut value = Some(2);
        let mut show = |ui: &mut Ui| {
            dropdown(ui, &DARK, "Number", &mut value, &OPTIONS);
        };
        let mut screen = Screen::new();
        screen.click(pos2(100.0, 20.0), &mut show);
        screen.frame(vec![], &mut show);
        screen.click(pos2(100.0, 60.0), &mut show);
        assert_eq!(value, Some(1));
    }
}
