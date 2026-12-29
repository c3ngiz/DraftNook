//! Drawing that several widgets share.

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Response, Shadow, Stroke, StrokeKind,
    Ui, pos2,
};

use crate::fonts::{self, Icon};
use crate::tokens::{Theme, radius, space};

/// Draws the background of a control, with a resting hairline border that strengthens
/// while the pointer is over it, plus a focus ring for keyboard navigation.
pub(crate) fn control(ui: &Ui, theme: &Theme, response: &Response, fill: Color32) {
    let hover = hover_t(ui, response);
    let outline = lerp_color(theme.border_subtle, theme.border_strong, hover);
    frame(ui, response.rect, fill, outline);
    focus_ring(ui, theme, response.rect, response);
}

pub(crate) fn hover_outline(theme: &Theme, hovered: bool) -> Color32 {
    if hovered {
        theme.border_strong
    } else {
        theme.border_subtle
    }
}

pub(crate) fn frame(ui: &Ui, rect: Rect, fill: Color32, outline: Color32) {
    let outline = Stroke::new(1.0, outline);
    ui.painter()
        .rect(rect, radius::CONTROL, fill, outline, StrokeKind::Inside);
}

/// Smoothly interpolates two colors component-by-component.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix =
        |x: u8, y: u8| -> u8 { (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8 };
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Smooth 0..1 hover progress for an interactive widget.
pub fn hover_t(ui: &Ui, response: &Response) -> f32 {
    ui.ctx().animate_bool_responsive(
        response.id.with("hover"),
        response.hovered() && ui.is_enabled(),
    )
}

/// Smooth 0..1 press progress for an interactive widget.
pub fn press_t(ui: &Ui, response: &Response) -> f32 {
    ui.ctx().animate_bool_responsive(
        response.id.with("press"),
        response.is_pointer_button_down_on() && ui.is_enabled(),
    )
}

/// Adds a pointing-hand cursor when the widget is enabled.
pub fn pointing(ui: &Ui, response: Response) -> Response {
    if ui.is_enabled() {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Paints a soft drop shadow behind a rounded rectangle.
pub fn drop_shadow(ui: &Ui, rect: Rect, corner_radius: u8, offset_y: i8, blur: u8, color: Color32) {
    if color.a() == 0 {
        return;
    }
    let shadow = Shadow {
        offset: [0, offset_y],
        blur,
        spread: 0,
        color,
    };
    ui.painter()
        .add(shadow.as_shape(rect, CornerRadius::same(corner_radius)));
}

/// Paints a subtle 1px inner light highlight along the top edge of an elevated surface.
pub fn top_sheen(ui: &Ui, rect: Rect, corner_radius: u8, alpha: f32) {
    if alpha <= 0.005 {
        return;
    }
    let inset = f32::from(corner_radius).min(rect.width() * 0.25);
    let y = rect.top() + 0.75;
    let color = Color32::WHITE.gamma_multiply(alpha.clamp(0.0, 1.0));
    ui.painter().line_segment(
        [pos2(rect.left() + inset, y), pos2(rect.right() - inset, y)],
        Stroke::new(1.0, color),
    );
}

/// Shows that a control has the keyboard focus, and scrolls to it if it was reached
/// with the keyboard outside the visible area.
pub fn focus_ring(ui: &Ui, theme: &Theme, rect: Rect, response: &Response) {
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
