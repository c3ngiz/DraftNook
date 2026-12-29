//! A text field that reports one change per edit, not one per key.

use egui::text_selection::CCursorRange;
use egui::{Align2, Frame, Id, Key, Margin, Rect, Sense, TextEdit, Ui, UiBuilder, vec2};

use crate::fonts::{self, Icon};
use crate::tokens::{Theme, height, space};
use crate::{list, paint};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldResult {
    Unchanged,
    /// Enter was pressed or the field was left, and the text is different now.
    Committed,
    /// Esc was pressed. The value is the same as before.
    Cancelled,
}

/// A field for one line of text, as wide as the space it is given.
///
/// `name` is what screen readers say and must be unique within `ui`. `value` changes
/// only when the result is `Committed`; until then egui remembers what was typed.
pub fn text_field(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    value: &mut String,
    error: Option<&str>,
) -> FieldResult {
    ui.vertical(|ui| {
        let size = vec2(ui.available_width(), height::CONTROL);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let id = ui.make_persistent_id(name);

        let outline = if error.is_some() {
            theme.status_danger
        } else {
            paint::hover_outline(theme, ui.is_enabled() && ui.rect_contains_pointer(rect))
        };
        paint::frame(ui, rect, theme.surface_field, outline);
        let result = text_input(ui, theme, id, name, value, rect);
        let has_focus = ui.memory(|memory| memory.has_focus(id));
        paint::ring(ui, theme, rect, has_focus);
        if value.is_empty() && !has_focus {
            // Without a value, nobody would know what belongs here.
            let area = rect.shrink2(vec2(space::S, 0.0));
            list::draw_text(ui, area, name, theme.text_muted);
        }

        if let Some(error) = error {
            // A long one must not make the panel wider.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                let icon = fonts::icon(Icon::CircleAlert, fonts::size::BODY);
                ui.label(icon.color(theme.status_danger));
                ui.colored_label(theme.status_danger, error);
            });
        }
        result
    })
    .inner
}

/// A field that changes `value` with every key, for filtering a list.
pub fn search_field(ui: &mut Ui, theme: &Theme, name: &str, value: &mut String) -> egui::Response {
    field_with_icon(ui, theme, name, value, Some(Icon::Search))
}

/// A field that changes `value` with every key, for something that shows the result.
pub fn live_field(ui: &mut Ui, theme: &Theme, name: &str, value: &mut String) -> egui::Response {
    field_with_icon(ui, theme, name, value, None)
}

fn field_with_icon(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    value: &mut String,
    icon: Option<Icon>,
) -> egui::Response {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let id = ui.make_persistent_id(name);
    let outline = paint::hover_outline(theme, ui.rect_contains_pointer(rect));
    paint::frame(ui, rect, theme.surface_field, outline);
    let icon_width = icon.map_or(0.0, |_| fonts::size::ICON + space::XS);
    let has_clear = icon.is_some() && !value.is_empty();
    let clear_width = if has_clear { 24.0 } else { 0.0 };
    let margin = Margin {
        left: (space::S + icon_width) as i8,
        right: (space::S + clear_width) as i8,
        top: 0,
        bottom: 0,
    };
    if let Some(icon) = icon {
        ui.painter().text(
            rect.left_center() + vec2(space::S, 0.0),
            Align2::LEFT_CENTER,
            char::from(icon),
            fonts::icon_font(14.0),
            theme.text_muted,
        );
    }
    let field = ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        let field = TextEdit::singleline(value)
            .id(id)
            .hint_text(name)
            .frame(Frame::NONE.inner_margin(margin))
            .text_color(theme.text_primary)
            .align(Align2::LEFT_CENTER)
            .desired_width(rect.width())
            .min_size(rect.size());
        ui.add(field)
    });
    if has_clear {
        let clear_rect =
            Rect::from_center_size(rect.right_center() - vec2(space::M, 0.0), vec2(20.0, 20.0));
        let clear = ui.interact(clear_rect, id.with("clear"), Sense::click());
        let hover = paint::hover_t(ui, &clear);
        let color = paint::lerp_color(theme.text_muted, theme.text_primary, hover);
        paint::icon(ui, clear_rect.center(), Icon::X, 13.0, color);
        if paint::pointing(ui, clear).on_hover_text("Clear").clicked() {
            value.clear();
        }
    }
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_label(name));
    paint::ring(ui, theme, rect, ui.memory(|memory| memory.has_focus(id)));
    field.inner
}

/// A field that opens to change one text in place. Returns `true` when it should close,
/// because the text was accepted with Enter, cancelled with Esc, or left.
pub fn rename_field(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    value: &mut String,
    rect: Rect,
) -> bool {
    let id = ui.make_persistent_id((name, "rename"));
    let is_open = id.with("open");
    let step = ui.data(|data| data.get_temp(is_open).unwrap_or(0_u8));
    paint::frame(ui, rect, theme.surface_field, theme.accent_line);
    if step == 0 {
        // The click that opened the field is still being handled. egui would see it as a
        // click somewhere else and close the field, so it starts with the next frame.
        ui.data_mut(|data| data.insert_temp(is_open, 1_u8));
        ui.ctx().request_repaint();
        return false;
    }
    if step == 1 {
        ui.data_mut(|data| data.insert_temp(is_open, 2_u8));
        ui.memory_mut(|memory| memory.request_focus(id));
        // Nobody should type into a field below the edge of a list.
        ui.scroll_to_rect(rect, None);
    }
    text_input(ui, theme, id, name, value, rect);
    let done = !ui.memory(|memory| memory.has_focus(id));
    if done {
        ui.data_mut(|data| data.remove_temp::<u8>(is_open));
    }
    done
}

/// The editable text of a field, without its frame.
pub(crate) fn text_input(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    name: &str,
    value: &mut String,
    rect: Rect,
) -> FieldResult {
    let draft = ui.data(|data| data.get_temp::<String>(id));
    let mut text = draft.unwrap_or_else(|| value.clone());

    let output = ui
        .scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            TextEdit::singleline(&mut text)
                .id(id)
                .frame(Frame::NONE.inner_margin(Margin::symmetric(space::S as i8, 0)))
                .text_color(theme.text_primary)
                .align(Align2::LEFT_CENTER)
                .desired_width(rect.width())
                .min_size(rect.size())
                .show(ui)
        })
        .inner;
    let response = &output.response;
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_label(name));

    // With Tab, the first key replaces the old text. A click places the cursor instead.
    if response.gained_focus() && !ui.input(|input| input.pointer.any_pressed()) {
        let mut state = output.state;
        let everything = CCursorRange::select_all(&output.galley);
        state.cursor.set_char_range(Some(everything));
        state.store(ui.ctx(), id);
    }

    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, text));
        return FieldResult::Unchanged;
    }
    ui.data_mut(|data| data.remove_temp::<String>(id));
    // Assistive technology can set a text without giving the field the focus.
    if response.lost_focus() || response.changed() {
        let cancelled = ui.input(|input| input.key_pressed(Key::Escape));
        finish(value, text, cancelled)
    } else {
        FieldResult::Unchanged
    }
}

fn finish(value: &mut String, text: String, cancelled: bool) -> FieldResult {
    if cancelled {
        FieldResult::Cancelled
    } else if text == *value {
        FieldResult::Unchanged
    } else {
        *value = text;
        FieldResult::Committed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::{Event, pos2};

    /// Shows a field containing "old", runs the steps, and returns the value and
    /// every result except `Unchanged`.
    fn run(steps: impl FnOnce(&mut Screen, &mut dyn FnMut(&mut Ui))) -> (String, Vec<FieldResult>) {
        let mut value = "old".to_owned();
        let mut results = vec![];
        let mut show = |ui: &mut Ui| {
            let result = text_field(ui, &DARK, "Name", &mut value, None);
            if result != FieldResult::Unchanged {
                results.push(result);
            }
        };
        let mut screen = Screen::new();
        screen.frame(vec![], &mut show);
        steps(&mut screen, &mut show);
        screen.frame(vec![], &mut show);
        (value, results)
    }

    fn typed(text: &str) -> Vec<Event> {
        vec![Event::Text(text.to_owned())]
    }

    #[test]
    fn enter_commits_once() {
        let (value, results) = run(|screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.frame(typed("ne"), &mut show);
            screen.frame(typed("w"), &mut show);
            screen.press(Key::Enter, &mut show);
        });
        assert_eq!(
            (value.as_str(), results),
            ("new", vec![FieldResult::Committed])
        );
    }

    #[test]
    fn leaving_commits_once() {
        let (value, results) = run(|screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.frame(typed("new"), &mut show);
            screen.click(pos2(200.0, 250.0), &mut show);
        });
        assert_eq!(
            (value.as_str(), results),
            ("new", vec![FieldResult::Committed])
        );
    }

    #[test]
    fn escape_restores_the_value() {
        let (value, results) = run(|screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.frame(typed("new"), &mut show);
            screen.press(Key::Escape, &mut show);
        });
        assert_eq!(
            (value.as_str(), results),
            ("old", vec![FieldResult::Cancelled])
        );
    }

    #[test]
    fn leaving_without_a_change_reports_nothing() {
        let (value, results) = run(|screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.press(Key::Enter, &mut show);
        });
        assert_eq!((value.as_str(), results), ("old", vec![]));
    }

    #[test]
    fn a_rename_field_starts_selected_and_closes_once() {
        let mut value = "old".to_owned();
        let mut open = false;
        let mut show = |ui: &mut Ui| {
            // Like a double-click on a name: the field opens with the release.
            open |= ui.input(|input| input.pointer.any_click());
            let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 28.0));
            if open && rename_field(ui, &DARK, "Name", &mut value, rect) {
                open = false;
            }
        };
        let mut screen = Screen::new();
        screen.click(pos2(20.0, 20.0), &mut show);
        screen.frame(vec![], &mut show);
        screen.frame(typed("new"), &mut show);
        screen.press(Key::Enter, &mut show);
        assert!(!open);
        assert_eq!(value, "new");
    }

    #[test]
    fn a_click_places_the_cursor() {
        let (value, _) = run(|screen, mut show| {
            screen.click(pos2(300.0, 20.0), &mut show);
            screen.frame(typed("er"), &mut show);
            screen.press(Key::Enter, &mut show);
        });
        assert_eq!(value, "older");
    }
}
