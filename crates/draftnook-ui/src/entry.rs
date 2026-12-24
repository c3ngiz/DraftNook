//! One entry of a list of events: what happened, and when.

use egui::accesskit::Role;
use egui::{Color32, Frame, Label, Margin, Response, RichText, Sense, Ui, UiBuilder, WidgetInfo};

use crate::paint;
use crate::tokens::{Theme, radius, space};

pub struct EntryResponse {
    pub response: Response,
    /// What `content` returned. It only exists while the entry is open.
    pub button: Option<Response>,
}

impl EntryResponse {
    /// Whether the entry should be open: below the pointer, or with the keyboard focus on
    /// it or on its button.
    pub fn is_active(&self) -> bool {
        let has_focus = self.response.has_focus();
        let button = self.button.as_ref();
        self.response.contains_pointer() || has_focus || button.is_some_and(Response::has_focus)
    }
}

/// The caller remembers which entry is open, so there is only one.
pub fn entry(
    ui: &mut Ui,
    theme: &Theme,
    (text, detail): (&str, &str),
    is_open: bool,
    content: impl FnOnce(&mut Ui) -> Option<Response>,
) -> EntryResponse {
    // The entry comes before its content, so that clicks on the button reach the button.
    let builder = UiBuilder::new().sense(Sense::click());
    let result = ui.scope_builder(builder, |ui| {
        let (fill, muted) = match is_open {
            // Muted text would be too weak on this color.
            true => (theme.surface_selected, theme.text_primary),
            false => (Color32::TRANSPARENT, theme.text_muted),
        };
        let frame = Frame::new()
            .fill(fill)
            .corner_radius(radius::CONTROL)
            .inner_margin(Margin::same(space::S as i8));
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = space::XXS;
            // A name in it can be long, and there is only room for one line.
            ui.add(Label::new(text).truncate().selectable(false));
            ui.add(Label::new(RichText::new(detail).color(muted)).selectable(false));
            if !is_open {
                return None;
            }
            ui.add_space(space::XS);
            content(ui)
        });
        shown.inner
    });
    let response = result.response;
    // A finger has no pointer that stays, so a tap keeps the entry open.
    if response.clicked() {
        response.request_focus();
    }
    response.widget_info(|| WidgetInfo::labeled(Role::ListItem, true, format!("{text}, {detail}")));
    paint::focus_ring(ui, theme, response.rect.shrink(3.0), &response);
    EntryResponse {
        response,
        button: result.inner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use crate::{Icon, wide_button};
    use egui::{Key, pos2};

    /// Shows three entries, and returns the one whose button was clicked.
    fn run(steps: impl FnOnce(&mut Screen, &mut dyn FnMut(&mut Ui))) -> Option<usize> {
        let (mut open, mut clicked) = (None, None);
        let mut show = |ui: &mut Ui| {
            let mut active = None;
            for index in 0..3 {
                ui.push_id(index, |ui| {
                    let button = |ui: &mut Ui| {
                        let fill = DARK.surface_field;
                        Some(wide_button(ui, &DARK, Icon::Undo2, "Undo", fill))
                    };
                    let is_open = open == Some(index);
                    let entry = entry(ui, &DARK, ("Changed", "now"), is_open, button);
                    if entry.is_active() {
                        active = Some(index);
                    }
                    if entry.button.is_some_and(|button| button.clicked()) {
                        clicked = Some(index);
                    }
                });
            }
            open = active;
        };
        let mut screen = Screen::new();
        screen.frame(vec![], &mut show);
        steps(&mut screen, &mut show);
        clicked
    }

    #[test]
    fn the_keyboard_reaches_the_button_of_an_entry() {
        let clicked = run(|screen, mut show| {
            for key in [Key::Tab, Key::Tab, Key::Enter] {
                screen.press(key, &mut show);
            }
        });
        assert_eq!(clicked, Some(0));
    }

    #[test]
    fn the_pointer_opens_an_entry_and_clicks_its_button() {
        let clicked = run(|screen, mut show| {
            screen.click(pos2(100.0, 30.0), &mut show);
            screen.click(pos2(100.0, 70.0), &mut show);
        });
        assert_eq!(clicked, Some(0));
    }
}
