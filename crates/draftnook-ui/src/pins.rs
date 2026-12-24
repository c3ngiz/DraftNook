//! Chooses the sides that something is attached to.

use egui::{Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, vec2};

use crate::paint;
use crate::tokens::{Theme, space};

const NAMES: [&str; 4] = ["Attach top", "Attach right", "Attach bottom", "Attach left"];
/// The side of the square in the middle.
const INNER: f32 = 20.0;

/// `sides` are in the order top, right, bottom, left. Returns whether one has changed.
pub fn pins(ui: &mut Ui, theme: &Theme, height: f32, sides: &mut [bool; 4]) -> bool {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    paint::frame(ui, area, theme.surface_field, egui::Color32::TRANSPARENT);
    let inner = Rect::from_center_size(area.center(), Vec2::splat(INNER));
    paint::frame(ui, inner, egui::Color32::TRANSPARENT, theme.text_muted);
    let directions = [
        vec2(0.0, -1.0),
        vec2(1.0, 0.0),
        vec2(0.0, 1.0),
        vec2(-1.0, 0.0),
    ];
    let mut changed = false;
    for ((side, name), direction) in sides.iter_mut().zip(NAMES).zip(directions) {
        let center = area.center();
        let start = center + direction * INNER / 2.0;
        let end = center + direction * (area.size() / 2.0 - Vec2::splat(space::XS));
        let across = direction.rot90() * INNER / 2.0;
        let place = Rect::from_two_pos(start - across, end + across);
        let id = ui.make_persistent_id(name);
        let response = ui.interact(place, id, Sense::click());
        let (enabled, selected) = (ui.is_enabled(), *side);
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, selected, name));
        let color = match (selected, response.hovered()) {
            (true, _) => theme.accent_line,
            (false, true) => theme.text_primary,
            (false, false) => theme.border_strong,
        };
        let width = if selected { 3.0 } else { 1.0 };
        ui.painter()
            .line_segment([start, end], Stroke::new(width, color));
        paint::focus_ring(ui, theme, place, &response);
        if response.clicked() {
            *side = !*side;
            changed = true;
        }
        response.on_hover_text(name);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::pos2;

    #[test]
    fn a_click_attaches_a_side_and_removes_it() {
        let mut screen = Screen::new();
        let mut sides = [true, false, false, true];
        // The window is 400 wide.
        for expected in [[true, true, false, true], [true, false, false, true]] {
            screen.click(pos2(350.0, 8.0 + 32.0), |ui| {
                pins(ui, &DARK, 64.0, &mut sides);
            });
            assert_eq!(sides, expected);
        }
    }
}
