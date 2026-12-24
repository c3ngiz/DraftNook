//! The rulers at the top and on the left of the canvas, and the lines from them.

use std::f32::consts::FRAC_PI_2;

use draftnook_doc::kurbo::{Point, Rect as PageRect};
use draftnook_editor::{Editor, RULER_SIZE};
use draftnook_ui::fonts;
use draftnook_ui::tokens::{Theme, space};
use eframe::egui::epaint::TextShape;
use eframe::egui::{Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};

use crate::canvas::overlay::{canvas_point, position};

/// Closer numbers would touch each other, in screen pixels.
const MIN_DISTANCE: f64 = 50.0;
const TICK: f32 = 5.0;

pub fn show(ui: &Ui, theme: &Theme, editor: &Editor) {
    if !editor.shows_rulers() {
        return;
    }
    let stroke = Stroke::new(1.0, theme.canvas_guide);
    for line in editor.ruler_lines() {
        let ends = [line.line.p0, line.line.p1].map(|end| position(ui, editor, end));
        ui.painter().line_segment(ends, stroke);
    }
    for axis in [1, 0] {
        ruler(ui, theme, editor, axis);
    }
}

/// `axis` is 0 for the ruler at the top, which counts x, and 1 for the one on the left.
fn ruler(ui: &Ui, theme: &Theme, editor: &Editor, axis: usize) {
    let area = ui.max_rect();
    let width = RULER_SIZE as f32;
    // A place on the ruler: how far along it, and how far from the outside.
    let place = |along: f32, across: f32| match axis {
        0 => pos2(along, area.top() + across),
        _ => pos2(area.left() + across, along),
    };
    let (start, end) = match axis {
        0 => (area.left(), area.right()),
        _ => (area.top(), area.bottom()),
    };
    let painter = ui.painter().with_clip_rect(area);
    let strip = |from, to| Rect::from_two_pos(place(from, 0.0), place(to, width));
    painter.rect_filled(strip(start, end), 0, theme.surface_panel);
    let on_screen = |value: f64| {
        let point = position(ui, editor, Point::new(value, value));
        [point.x, point.y][axis]
    };
    let items = editor.selected_items().map(|item| item.bounds());
    if let Some(selected) = items.reduce(|all, item| all.union(item)) {
        let PageRect { x0, y0, x1, y1 } = selected;
        let (from, to) = [(x0, x1), (y0, y1)][axis];
        let selected = strip(on_screen(from), on_screen(to));
        // The numbers must stay readable on it.
        painter.rect_filled(selected, 0, theme.canvas_selection.gamma_multiply(0.3));
    }
    let border = [place(start, width), place(end, width)];
    painter.line_segment(border, Stroke::new(1.0, theme.border_subtle));

    let step = step(editor.view.zoom());
    let corner = |at: Pos2| {
        let page = editor.view.to_page(canvas_point(ui, at));
        [page.x, page.y][axis]
    };
    let first = (corner(area.min) / step).floor() as i64;
    let last = (corner(area.max) / step).ceil() as i64;
    for index in first..=last {
        let value = index as f64 * step;
        let at = on_screen(value);
        let tick = [place(at, width - TICK), place(at, width)];
        painter.line_segment(tick, Stroke::new(1.0, theme.text_muted));
        let font = fonts::regular(fonts::size::LABEL);
        let color = theme.text_primary;
        let text = painter.layout_no_wrap(value.to_string(), font, color);
        let beside = Vec2::splat(space::XXS);
        let text = match axis {
            0 => TextShape::new(place(at, 0.0) + beside, text, color),
            // Turned, so that long numbers fit. They are read from the bottom to the top.
            _ => {
                let length = text.size().x;
                let start = place(at, 0.0) + vec2(beside.x, length + beside.y);
                TextShape::new(start, text, color).with_angle(-FRAC_PI_2)
            }
        };
        painter.add(text);
    }
    if axis == 0 {
        let square = Rect::from_min_size(area.min, Vec2::splat(width));
        painter.rect_filled(square, 0, theme.surface_panel);
    }
}

/// From one number to the next: 1, 2 or 5, with any number of zeros.
fn step(zoom: f64) -> f64 {
    let least = MIN_DISTANCE / zoom;
    let mut power = 1.0;
    loop {
        for digit in [1.0, 2.0, 5.0] {
            if digit * power >= least {
                return digit * power;
            }
        }
        power *= 10.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_never_touch_and_are_never_far_apart() {
        for (zoom, expected) in [(1.0, 50.0), (0.02, 5000.0), (2.0, 50.0), (64.0, 1.0)] {
            assert_eq!(step(zoom), expected, "zoom {zoom}");
        }
        for percent in 2..=6400 {
            let zoom = f64::from(percent) / 100.0;
            let distance = step(zoom) * zoom;
            assert!((MIN_DISTANCE..=2.5 * MIN_DISTANCE).contains(&distance));
        }
    }
}
