//! Drawing that several widgets share.

use egui::{Color32, Response, Stroke, StrokeKind, Ui};

use crate::tokens::{Theme, radius};

/// Draws the background of a control, with an outline while the pointer is over it
/// and a ring while it has the keyboard focus.
pub(crate) fn control(ui: &Ui, theme: &Theme, response: &Response, fill: Color32) {
    let outline = if response.hovered() {
        theme.border_strong
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(
        response.rect,
        radius::CONTROL,
        fill,
        Stroke::new(1.0, outline),
        StrokeKind::Inside,
    );
    focus_ring(ui, theme, response);
}

/// The ring keeps a small distance, so it is also visible around a control that is
/// filled with the accent color.
pub(crate) fn focus_ring(ui: &Ui, theme: &Theme, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(1.0),
            radius::CONTROL + 1,
            Stroke::new(2.0, theme.accent),
            StrokeKind::Outside,
        );
    }
}
