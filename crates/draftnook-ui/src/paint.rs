//! Drawing that several widgets share.

use egui::{Align2, Color32, Pos2, Rect, Response, Stroke, StrokeKind, Ui};

use crate::fonts::{self, Icon};
use crate::tokens::{Theme, radius, space};

/// Draws the background of a control, with an outline while the pointer is over it
/// and a ring while it has the keyboard focus.
pub(crate) fn control(ui: &Ui, theme: &Theme, response: &Response, fill: Color32) {
    let outline = hover_outline(theme, response.hovered());
    frame(ui, response.rect, fill, outline);
    focus_ring(ui, theme, response.rect, response);
}

pub(crate) fn hover_outline(theme: &Theme, hovered: bool) -> Color32 {
    if hovered {
        theme.border_strong
    } else {
        Color32::TRANSPARENT
    }
}

pub(crate) fn frame(ui: &Ui, rect: Rect, fill: Color32, outline: Color32) {
    let outline = Stroke::new(1.0, outline);
    ui.painter()
        .rect(rect, radius::CONTROL, fill, outline, StrokeKind::Inside);
}

/// Shows that a control has the keyboard focus, and scrolls to it if it was reached
/// with the keyboard outside the visible area.
pub(crate) fn focus_ring(ui: &Ui, theme: &Theme, rect: Rect, response: &Response) {
    if response.gained_focus() {
        ui.scroll_to_rect(rect.expand(space::S), None);
    }
    ring(ui, theme, rect, response.has_focus());
}

/// The ring keeps a small distance, so it is also visible around a control that is
/// filled with the accent color.
pub(crate) fn ring(ui: &Ui, theme: &Theme, rect: Rect, focused: bool) {
    if focused {
        ui.painter().rect_stroke(
            rect.expand(1.0),
            radius::CONTROL + 1,
            Stroke::new(2.0, theme.accent_line),
            StrokeKind::Outside,
        );
    }
}

pub(crate) fn icon(ui: &Ui, center: Pos2, icon: Icon, size: f32, color: Color32) {
    let font = fonts::icon_font(size);
    ui.painter()
        .text(center, Align2::CENTER_CENTER, char::from(icon), font, color);
}
