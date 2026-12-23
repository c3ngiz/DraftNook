//! A field for a longer text.

use egui::{Align2, Frame, Margin, Response, ScrollArea, TextEdit, Ui};

use crate::paint;
use crate::tokens::{Theme, space};

/// Fills the space that is left, and scrolls when the text needs more. Changes `value` with
/// every key. `name` is what screen readers say, and it is shown while there is no text.
pub fn text_area(ui: &mut Ui, theme: &Theme, name: &str, value: &mut String) -> Response {
    let rect = ui.available_rect_before_wrap();
    let id = ui.make_persistent_id(name);
    let outline = paint::hover_outline(theme, ui.rect_contains_pointer(rect));
    paint::frame(ui, rect, theme.surface_field, outline);
    let area = ScrollArea::vertical().auto_shrink(false);
    let response = area.show(ui, |ui| {
        let field = TextEdit::multiline(value)
            .id(id)
            .hint_text(name)
            .frame(Frame::NONE.inner_margin(Margin::same(space::S as i8)))
            .text_color(theme.text_primary)
            .align(Align2::LEFT_TOP)
            .desired_width(rect.width())
            .min_size(rect.size());
        ui.add(field)
    });
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_label(name));
    paint::ring(ui, theme, rect, response.inner.has_focus());
    response.inner
}
