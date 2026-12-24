//! A part of a side panel with a title.

use egui::{Align, Layout, RichText, Ui};

use crate::fonts::{self, Icon};
use crate::icon_button;
use crate::tokens::{Theme, height, space};

/// Draws a line, the title, and the content below. `action` is a button on the right of
/// the title. Returns whether it was clicked, and what the content returned.
pub fn section<T>(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    action: Option<(Icon, &str)>,
    content: impl FnOnce(&mut Ui) -> T,
) -> (bool, T) {
    let action = |ui: &mut Ui| {
        action.is_some_and(|(icon, name)| {
            let button = icon_button(ui, theme, icon, name, None, false);
            button.clicked()
        })
    };
    section_with(ui, title, action, content)
}

/// Like `section`, with any buttons on the right of the title. The first one is on the
/// right end.
pub fn section_with<A, T>(
    ui: &mut Ui,
    title: &str,
    actions: impl FnOnce(&mut Ui) -> A,
    content: impl FnOnce(&mut Ui) -> T,
) -> (A, T) {
    ui.separator();
    let row = ui.horizontal(|ui| {
        ui.set_min_height(height::CONTROL);
        ui.label(RichText::new(title).font(fonts::semibold(fonts::size::BODY)));
        ui.with_layout(Layout::right_to_left(Align::Center), actions)
            .inner
    });
    let content = ui.push_id(title, content).inner;
    ui.add_space(space::XS);
    (row.inner, content)
}

/// The one line of a section without content: a weak title and its buttons. Several of
/// them stand together, so they have no line between them.
pub fn empty_section<A>(ui: &mut Ui, title: &str, actions: impl FnOnce(&mut Ui) -> A) -> A {
    let row = ui.horizontal(|ui| {
        ui.set_min_height(height::CONTROL);
        ui.weak(title);
        ui.with_layout(Layout::right_to_left(Align::Center), actions)
            .inner
    });
    row.inner
}

/// Two controls next to each other.
pub fn pair<A, B>(
    ui: &mut Ui,
    left: impl FnOnce(&mut Ui) -> A,
    right: impl FnOnce(&mut Ui) -> B,
) -> (A, B) {
    ui.columns_const(|[first, second]| (left(first), right(second)))
}
