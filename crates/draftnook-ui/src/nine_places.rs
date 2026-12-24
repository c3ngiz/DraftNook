//! Chooses one of nine places in a box, such as "top left" or "center".

use egui::{Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2};

use crate::paint;
use crate::tokens::{Theme, radius, space};

const NAMES: [[&str; 3]; 3] = [
    ["Top left", "Top center", "Top right"],
    ["Middle left", "Center", "Middle right"],
    ["Bottom left", "Bottom center", "Bottom right"],
];
const DOT_SIZE: f32 = 4.0;

/// `value` is the column and the row, each from 0 to 2. `None` means mixed. Returns
/// whether it changed.
pub fn nine_places(
    ui: &mut Ui,
    theme: &Theme,
    height: f32,
    value: &mut Option<[usize; 2]>,
) -> bool {
    let old = *value;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    paint::frame(ui, area, theme.surface_field, egui::Color32::TRANSPARENT);
    let area = area.shrink(space::XXS);
    let cell_size = area.size() / 3.0;
    for (row, names) in NAMES.into_iter().enumerate() {
        for (column, name) in names.into_iter().enumerate() {
            let place = [column, row];
            let offset = vec2(column as f32, row as f32) * cell_size;
            let cell = Rect::from_min_size(area.min + offset, cell_size);
            let id = ui.make_persistent_id(name);
            let response = ui.interact(cell, id, Sense::click());
            let (enabled, selected) = (ui.is_enabled(), old == Some(place));
            response
                .widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, name));
            let (size, color) = if selected {
                (3.0 * DOT_SIZE, theme.text_primary)
            } else if response.hovered() {
                (2.0 * DOT_SIZE, theme.text_primary)
            } else {
                (DOT_SIZE, theme.text_muted)
            };
            let dot = Rect::from_center_size(cell.center(), Vec2::splat(size));
            ui.painter().rect_filled(dot, radius::CONTROL / 2, color);
            paint::focus_ring(ui, theme, cell, &response);
            if response.clicked() {
                *value = Some(place);
            }
            response.on_hover_text(name);
        }
    }
    *value != old
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::pos2;

    #[test]
    fn a_click_chooses_a_place() {
        let mut screen = Screen::new();
        let mut value = None;
        let mut changes = 0;
        // The window is 400 wide.
        for _ in 0..2 {
            screen.click(pos2(350.0, 8.0 + 30.0), |ui| {
                changes += u32::from(nine_places(ui, &DARK, 60.0, &mut value));
            });
        }
        assert_eq!(value, Some([2, 1]));
        assert_eq!(changes, 1);
    }
}
