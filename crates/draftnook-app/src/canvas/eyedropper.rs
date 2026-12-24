//! Reads a color from the canvas, with a magnifier next to the pointer.

use draftnook_doc::Color;
use draftnook_doc::kurbo::Affine;
use draftnook_editor::Editor;
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{Rgba, Theme, eyedropper, to_hex};
use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};

/// How many pixels the magnifier shows in each direction. Odd, so one is in the middle.
const PIXELS: u32 = 11;
const PIXEL_SIZE: f32 = 9.0;

/// Covers the canvas while a color is being picked, so clicks do not select anything.
pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor) {
    if !eyedropper::is_picking(ui.ctx()) {
        return;
    }
    let area = ui.max_rect();
    let response = ui.interact(
        area,
        ui.scope_id().with("eyedropper"),
        Sense::click_and_drag(),
    );
    if ui.input(|input| input.key_pressed(Key::Escape)) {
        eyedropper::finish(ui.ctx(), None);
        return;
    }
    let Some(pointer) = response.hover_pos() else {
        return;
    };
    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    let Some(pixels) = magnify(editor, pointer - area.min, ui.pixels_per_point()) else {
        return;
    };
    let middle = pixels[pixels.len() / 2];
    if response.clicked() {
        eyedropper::finish(ui.ctx(), Some(middle));
        return;
    }
    magnifier(ui, theme, pointer, &pixels, middle);
}

/// The pixels around a point of the canvas, row by row. They are drawn again in this
/// small size, so nothing has to be read back from the graphics card.
fn magnify(editor: &Editor, point: Vec2, scale: f32) -> Option<Vec<Rgba>> {
    let to_middle = f64::from(PIXELS / 2);
    let pixel = (point * scale).floor();
    let view = Affine::scale(scale.into()) * editor.view.to_affine();
    // The canvas also starts at whole pixels.
    let view = view.with_translation(view.translation().round());
    let offset = (
        to_middle - f64::from(pixel.x),
        to_middle - f64::from(pixel.y),
    );
    let view = Affine::translate(offset) * view;
    let picture = draftnook_render::render(editor.scene(), view, PIXELS, PIXELS)?;
    let page = editor.document().page(editor.page())?;
    let pixels = picture.pixels().iter().map(|pixel| {
        let color = pixel.demultiply();
        let [red, green, blue, alpha] =
            [color.red(), color.green(), color.blue(), color.alpha()].map(|v| f32::from(v) / 255.0);
        over([red, green, blue, alpha], page.background)
    });
    Some(pixels.collect())
}

/// The visible color, which is never transparent.
fn over([red, green, blue, alpha]: Rgba, back: Color) -> Rgba {
    let mix = |front: f32, back: f32| front * alpha + back * (1.0 - alpha);
    let [red, green, blue] = [
        mix(red, back.red),
        mix(green, back.green),
        mix(blue, back.blue),
    ];
    [red, green, blue, 1.0]
}

fn magnifier(ui: &Ui, theme: &Theme, pointer: Pos2, pixels: &[Rgba], middle: Rgba) {
    let side = PIXELS as f32 * PIXEL_SIZE;
    let size = vec2(side, side + height::CONTROL);
    let area = ui.max_rect();
    // To the right of the pointer, or on the other side where the canvas ends.
    let place = |pointer: f32, size: f32, end: f32| match pointer + space::L + size <= end {
        true => pointer + space::L,
        false => pointer - space::L - size,
    };
    let corner = Pos2::new(
        place(pointer.x, size.x, area.right()),
        place(pointer.y, size.y, area.bottom()),
    );
    let rect = Rect::from_min_size(corner, size);
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme.surface_panel);
    let square = |index: usize| {
        let (x, y) = (index % PIXELS as usize, index / PIXELS as usize);
        let corner = corner + PIXEL_SIZE * vec2(x as f32, y as f32);
        Rect::from_min_size(corner, Vec2::splat(PIXEL_SIZE))
    };
    for (index, color) in pixels.iter().enumerate() {
        let [red, green, blue, _] = color.map(|part| (part * 255.0).round() as u8);
        painter.rect_filled(square(index), 0.0, Color32::from_rgb(red, green, blue));
    }
    let mark = square(pixels.len() / 2);
    let kind = StrokeKind::Outside;
    painter.rect_stroke(mark, 0.0, Stroke::new(2.0, theme.surface_app), kind);
    painter.rect_stroke(mark, 0.0, Stroke::new(1.0, theme.text_primary), kind);
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme.border_strong), kind);
    let text = rect.center_bottom() - vec2(0.0, height::CONTROL / 2.0);
    let font = FontId::proportional(draftnook_ui::fonts::size::BODY);
    painter.text(
        text,
        Align2::CENTER_CENTER,
        to_hex(middle),
        font,
        theme.text_primary,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Document, Node, Parent, kurbo};

    #[test]
    fn reads_the_pixel_under_the_pointer() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let rect = kurbo::Rect::new(10.0, 10.0, 20.0, 20.0);
        let color = Color::hex(0x7C3AED);
        let node = Node::rectangle(Parent::Page(page), "Rectangle", rect, color);
        document.add_node(node).unwrap();
        let background = to_hex(over([0.0; 4], document.pages()[0].background));
        let editor = Editor::new(document);
        for (point, expected) in [(10.0, "7C3AED"), (19.9, "7C3AED"), (9.9, &background)] {
            let pixels = magnify(&editor, Vec2::splat(point), 1.0).unwrap();
            assert_eq!(to_hex(pixels[pixels.len() / 2]), expected, "{point}");
        }
    }
}
