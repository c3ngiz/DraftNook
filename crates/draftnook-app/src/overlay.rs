//! Lines and labels on top of the canvas. They keep their size at every zoom level.

use draftnook_doc::Color;
use draftnook_doc::kurbo::{Point, Rect as PageRect};
use draftnook_editor::Editor;
use draftnook_scene::SceneItem;
use draftnook_ui::fonts;
use draftnook_ui::tokens::{Theme, radius, space};
use eframe::egui::{Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

const HANDLE_SIZE: f32 = 8.0;

pub fn show(ui: &Ui, theme: &Theme, editor: &Editor) {
    if let Some(frame) = editor.drop_target() {
        outline(ui, theme, editor, frame, 3.0);
    }
    for item in editor.selected_items() {
        outline(ui, theme, editor, item, 1.0);
        if editor.is_typing() {
            continue;
        }
        if !editor.is_dragging() && !item.locked {
            handles(ui, theme, editor, item);
        }
        size_label(ui, theme, editor, item);
    }
}

/// Our colors are independent of the user interface library.
pub fn color32(color: Color) -> Color32 {
    let part = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(
        part(color.red),
        part(color.green),
        part(color.blue),
        part(color.alpha),
    )
}

/// Converts a point of the page into a point of the window.
pub fn position(ui: &Ui, editor: &Editor, page: Point) -> Pos2 {
    let point = editor.view.to_screen(page);
    ui.max_rect().min + vec2(point.x as f32, point.y as f32)
}

fn outline(ui: &Ui, theme: &Theme, editor: &Editor, item: &SceneItem, width: f32) {
    let PageRect { x0, y0, x1, y1 } = item.size.to_rect();
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
        .map(|corner| position(ui, editor, item.transform * Point::from(corner)));
    let stroke = Stroke::new(width, theme.canvas_selection);
    ui.painter().line(corners.to_vec(), stroke);
}

fn handles(ui: &Ui, theme: &Theme, editor: &Editor, item: &SceneItem) {
    let steps = [0.0, 0.5, 1.0];
    for (x, y) in steps.into_iter().flat_map(|x| steps.map(|y| (x, y))) {
        let is_end = y == 0.0 && x != 0.5;
        if (x, y) == (0.5, 0.5) || (editor.is_line(item.node) && !is_end) {
            continue;
        }
        let place = Point::new(x * item.size.width, y * item.size.height);
        let center = position(ui, editor, item.transform * place);
        ui.painter().rect(
            Rect::from_center_size(center, Vec2::splat(HANDLE_SIZE)),
            CornerRadius::ZERO,
            theme.canvas_background,
            Stroke::new(1.0, theme.canvas_selection),
            StrokeKind::Inside,
        );
    }
}

fn size_label(ui: &Ui, theme: &Theme, editor: &Editor, item: &SceneItem) {
    let mut text = number(item.size.width);
    if !editor.is_line(item.node) {
        text = format!("{text} × {}", number(item.size.height));
    }
    let font = fonts::semibold(fonts::size::LABEL);
    let text = ui.painter().layout_no_wrap(text, font, theme.text_primary);
    let bounds = item.bounds();
    let below = position(ui, editor, Point::new(bounds.center().x, bounds.y1));
    let size = text.size() + 2.0 * vec2(space::XS, space::XXS);
    let top_left = below + vec2(-size.x / 2.0, space::S);
    let rect = Rect::from_min_size(top_left, size);
    ui.painter()
        .rect_filled(rect, radius::CONTROL, theme.canvas_selection);
    let place = pos2(rect.left() + space::XS, rect.top() + space::XXS);
    ui.painter().galley(place, text, theme.text_primary);
}

/// At most two digits after the point, and none if they are zero.
fn number(value: f64) -> String {
    ((value * 100.0).round() / 100.0).to_string()
}
