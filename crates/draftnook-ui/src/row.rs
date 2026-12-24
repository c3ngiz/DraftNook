//! Rows with something at their right end.
//!
//! Tab goes through controls in the order in which the code makes them. A layout that fills
//! a row from the right makes the last control first, so Tab would go backwards. These
//! functions make everything from left to right.

use egui::{Align, Layout, Rect, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::tokens::{height, space};

/// The change of a size that nobody should see, not even for one frame.
const JUMP: f32 = 8.0;

/// Puts `content` at the right end of the free room. Its size is only known after it was
/// drawn, so this uses the size of the last frame.
pub fn right_end<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    let room = ui.available_rect_before_wrap();
    let id = ui.next_auto_id().with("right end");
    let old: Option<Vec2> = ui.data(|data| data.get_temp(id));
    let left = old.map_or(room.left(), |old| room.right() - old.x);
    // All of the room, or a button would cut its text off to fit into the old width.
    let start = pos2(left, room.top());
    // A small button in front of a large one is centered next to it.
    let height = old.map_or(room.height(), |old| old.y.max(room.height()));
    let builder = UiBuilder::new()
        .max_rect(Rect::from_min_size(start, vec2(room.width(), height)))
        .layout(Layout::left_to_right(Align::Center));
    let mut child = ui.new_child(builder);
    let result = content(&mut child);
    let area = child.min_rect();
    // Without the part that is too wide now. Otherwise, a panel would grow with it.
    ui.advance_cursor_after_rect(area.with_max_x(area.right().min(room.right())));
    let change = old.map_or(f32::INFINITY, |old| (old - area.size()).abs().max_elem());
    if change > 0.5 {
        ui.data_mut(|data| data.insert_temp(id, area.size()));
        if change > JUMP {
            ui.ctx()
                .request_discard("the right end of a row has a new size");
        } else {
            ui.ctx().request_repaint();
        }
    }
    result
}

/// A field that fills the row, and one icon button on its right.
pub fn with_button<A, B>(
    ui: &mut Ui,
    field: impl FnOnce(&mut Ui) -> A,
    button: impl FnOnce(&mut Ui) -> B,
) -> (A, B) {
    let size = vec2(ui.available_width(), height::CONTROL);
    let row = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let room = vec2(size.x - height::CONTROL - space::XS, height::CONTROL);
        let field = ui.allocate_ui(room, |ui| {
            ui.set_min_size(room);
            field(ui)
        });
        (field.inner, button(ui))
    };
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Min), row)
        .inner
}

#[cfg(test)]
mod tests {
    use egui::{Key, Modifiers, Response};

    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use crate::{ButtonKind, button, menu_button, number_field};

    #[test]
    fn a_longer_text_gets_more_room() {
        let mut screen = Screen::new();
        let mut widths = vec![];
        for label in ["9%", "100%", "9%"] {
            let mut width = 0.0;
            let show = |ui: &mut Ui| {
                let button = |ui: &mut Ui| {
                    menu_button::<()>(ui, &DARK, "Zoom", label, &[]);
                    width = ui.min_rect().width();
                };
                ui.horizontal(|ui| right_end(ui, button));
            };
            screen.frame(vec![], show);
            widths.push(width);
        }
        assert!(widths[1] > widths[0] + 5.0, "{widths:?}");
        assert_eq!(widths[0], widths[2]);
    }

    #[test]
    fn tab_goes_from_left_to_right() {
        let mut order = vec![];
        let mut edges = (0.0, 0.0);
        let mut show = |ui: &mut Ui| {
            let mut note = |name: &'static str, response: &Response| {
                if response.gained_focus() {
                    order.push(name);
                }
            };
            ui.horizontal(|ui| {
                let edge = ui.max_rect().right();
                right_end(ui, |ui| {
                    for name in ["one", "two"] {
                        let response = button(ui, &DARK, name, ButtonKind::Secondary);
                        note(name, &response);
                        edges = (response.rect.right(), edge);
                    }
                });
            });
            let field = |ui: &mut Ui| number_field(ui, &DARK, "X", Some(1.0), "");
            let end = |ui: &mut Ui| button(ui, &DARK, "+", ButtonKind::Secondary);
            let (_, response) = with_button(ui, field, end);
            note("three", &response);
        };
        let mut screen = Screen::new();
        for _ in 0..4 {
            screen.press(Key::Tab, &mut show);
        }
        for _ in 0..2 {
            screen.press_with(Modifiers::SHIFT, Key::Tab, &mut show);
        }
        assert_eq!(order, ["one", "two", "three", "two"]);
        assert!((edges.0 - edges.1).abs() < 1.0, "{edges:?}");
    }
}
