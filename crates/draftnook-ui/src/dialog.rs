//! A question that must be answered, and a message that can wait.

use egui::{
    Align, Align2, Area, Color32, Context, Frame, Id, Key, Layout, Margin, Modal, Popup, RichText,
    TextEdit, Ui, vec2,
};

use crate::fonts::{self, Icon};
use crate::tokens::{Theme, radius, space};
use crate::{ButtonKind, button, icon_button};

const DIALOG_WIDTH: f32 = 360.0;
const MESSAGE_WIDTH: f32 = 420.0;

/// Blocks everything else until one of the choices is taken. The first one has the
/// focus. Esc takes the last one, so that must be the harmless one.
pub fn dialog<T: Copy>(
    ctx: &Context,
    theme: &Theme,
    title: &str,
    text: &str,
    choices: &[(T, &str, ButtonKind)],
) -> Option<T> {
    dialog_with(ctx, theme, title, text, choices, |_| {})
}

/// Like `dialog`, with more to choose between the text and the buttons.
pub fn dialog_with<T: Copy>(
    ctx: &Context,
    theme: &Theme,
    title: &str,
    text: &str,
    choices: &[(T, &str, ButtonKind)],
    content: impl FnOnce(&mut Ui),
) -> Option<T> {
    dialog_sized(ctx, theme, DIALOG_WIDTH, title, text, choices, content)
}

/// Like `dialog_with`, with a fixed width so switching tabs or dynamic content never
/// shifts the modal horizontally.
pub fn dialog_sized<T: Copy>(
    ctx: &Context,
    theme: &Theme,
    width: f32,
    title: &str,
    text: &str,
    choices: &[(T, &str, ButtonKind)],
    content: impl FnOnce(&mut Ui),
) -> Option<T> {
    let id = Id::unique("dialog");
    let is_new = is_new(ctx, id);
    let frame = frame(theme).inner_margin(Margin::same(20));
    let modal = Modal::new(id).frame(frame);
    let choice = |index: Option<usize>| choices.get(index?).map(|(choice, ..)| *choice);
    let was_popup_open = Popup::is_any_open(ctx);
    let shown = modal.show(ctx, |ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        ui.label(RichText::new(title).font(fonts::semibold(fonts::size::DIALOG_TITLE)));
        ui.add_space(space::XS);
        ui.label(
            RichText::new(text)
                .color(theme.text_muted)
                .line_height(Some(19.0)),
        );
        ui.add_space(space::L);
        // Room for the focus ring of controls inside scrollable dialog bodies.
        ui.spacing_mut().scroll.content_margin = Margin::symmetric(4, 4);
        content(ui);
        let (sep, _) = ui.allocate_exact_size(vec2(width, 1.0), egui::Sense::hover());
        ui.painter().line_segment(
            [sep.left_center(), sep.right_center()],
            egui::Stroke::new(1.0, theme.border_subtle),
        );
        ui.add_space(space::M);
        let mut chosen = None;
        ui.horizontal(|ui| {
            crate::right_end(ui, |ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                let buttons: Vec<_> = choices
                    .iter()
                    .map(|(_, label, kind)| button(ui, theme, label, *kind))
                    .collect();
                chosen = buttons.iter().position(|button| button.clicked());
                let is_focus_free = ui.memory(|memory| memory.focused().is_none());
                if (is_new || is_focus_free)
                    && let Some(first) = buttons.first()
                {
                    first.request_focus();
                }
            });
        });
        chosen
    });
    // Esc first closes a list that is open inside.
    if was_popup_open {
        return choice(shown.inner);
    }
    let escape = ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape));
    let last = escape.then(|| choices.len().saturating_sub(1));
    choice(shown.inner.or(last))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageResult {
    Open,
    /// The button of the message was clicked.
    Action,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    Success,
    Problem,
}

/// A message at the top of the window that does not interrupt the work. It stays until
/// it is closed, so nobody misses that something went wrong.
pub fn message(
    ctx: &Context,
    theme: &Theme,
    kind: MessageKind,
    text: &str,
    action: Option<&str>,
) -> MessageResult {
    let (icon, color) = match kind {
        MessageKind::Success => (Icon::CircleCheck, theme.status_success),
        MessageKind::Problem => (Icon::TriangleAlert, theme.status_danger),
    };
    let mut result = MessageResult::Open;
    let area = Area::new(Id::unique("message")).anchor(Align2::CENTER_TOP, vec2(0.0, space::L));
    let content = |ui: &mut Ui| {
        ui.set_max_width(MESSAGE_WIDTH);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let buttons = |ui: &mut Ui| {
                if let Some(action) = action
                    && button(ui, theme, action, ButtonKind::Secondary).clicked()
                {
                    result = MessageResult::Action;
                }
                if icon_button(ui, theme, Icon::X, "Close", None, false).clicked() {
                    result = MessageResult::Closed;
                }
            };
            ui.horizontal(|ui| crate::right_end(ui, buttons));
            let line = |ui: &mut Ui| {
                ui.label(fonts::icon(icon, fonts::size::ICON).color(color));
                let mut value = text;
                ui.add(
                    TextEdit::multiline(&mut value)
                        .frame(Frame::NONE)
                        .background_color(Color32::TRANSPARENT)
                        .desired_rows(1)
                        .desired_width(f32::INFINITY)
                        .text_color(theme.text_primary),
                );
            };
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                // The first line is level with the buttons.
                let margin = Margin::symmetric(0, space::XS as i8);
                Frame::new().inner_margin(margin).show(ui, line);
            });
        });
    };
    area.show(ctx, |ui| {
        let margin = Margin::same(space::S as i8);
        frame(theme).inner_margin(margin).show(ui, content);
    });
    result
}

/// Whether this was not shown in the last frame. Call it once in every frame.
pub(crate) fn is_new(ctx: &Context, id: Id) -> bool {
    let frame_number = ctx.cumulative_frame_nr();
    let last: Option<u64> = ctx.data_mut(|data| {
        let last = data.get_temp(id);
        data.insert_temp(id, frame_number);
        last
    });
    last.is_none_or(|last| last + 1 < frame_number)
}

pub(crate) fn frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.surface_panel)
        .stroke(egui::Stroke::new(1.0, theme.border_subtle))
        .corner_radius(radius::MENU)
        .shadow(theme.shadow())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;

    #[test]
    fn enter_takes_the_first_choice_and_esc_the_last() {
        let choices = [
            ('s', "Save", ButtonKind::Primary),
            ('c', "Cancel", ButtonKind::Secondary),
        ];
        for (key, expected) in [(Key::Enter, 's'), (Key::Escape, 'c')] {
            let mut chosen = vec![];
            let mut screen = Screen::new();
            let mut show = |ui: &mut Ui| {
                chosen.extend(dialog(ui.ctx(), &DARK, "Save?", "Text", &choices));
            };
            screen.frame(vec![], &mut show);
            screen.frame(vec![], &mut show);
            screen.press(key, &mut show);
            assert_eq!(chosen, [expected]);
        }
    }
}
