//! A gradient whose stops can be moved, added and removed.

use egui::epaint::Mesh;
use egui::{Color32, Key, Modifiers, Rect, Sense, Shape, Stroke, Ui, WidgetInfo, lerp, pos2, vec2};

use crate::color::Rgba;
use crate::color_picker::{WIDTH, arrow_keys, checkerboard, color32, quad};
use crate::paint;
use crate::tokens::Theme;

const HEIGHT: f32 = 20.0;
const HANDLE_WIDTH: f32 = 8.0;

/// A place in a gradient that has exactly this color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorStop {
    /// From 0 to 1.
    pub offset: f32,
    pub color: Rgba,
}

/// A click on a free place adds a stop, dragging moves one. With the keyboard, up and
/// down choose a stop, left and right move it, and Delete removes it. Returns
/// `Some(false)` while the pointer drags and `Some(true)` when a change is complete.
pub fn gradient_bar(
    ui: &mut Ui,
    theme: &Theme,
    stops: &mut Vec<ColorStop>,
    selected: &mut usize,
) -> Option<bool> {
    let size = vec2(WIDTH, HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    *selected = (*selected).min(stops.len().checked_sub(1)?);
    let value = f64::from(stops[*selected].offset);
    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), value, "Gradient stop"));
    // The handles at both ends stay inside.
    let track = rect.shrink2(vec2(HANDLE_WIDTH / 2.0, 0.0));
    let x = |offset: f32| lerp(track.x_range(), offset);

    let has_changed = response.id.with("has changed");
    let mut result = None;
    if let Some(pointer) = response.interact_pointer_pos() {
        let offset = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let is_down = response.is_pointer_button_down_on();
        if is_down && ui.input(|input| input.pointer.any_pressed()) {
            response.request_focus();
            let is_near = |stop: &ColorStop| (x(stop.offset) - pointer.x).abs() <= HANDLE_WIDTH;
            let near = stops.iter().rposition(is_near);
            *selected = near.unwrap_or_else(|| {
                let color = color_at(stops, offset);
                let index = stops.partition_point(|stop| stop.offset <= offset);
                stops.insert(index, ColorStop { offset, color });
                index
            });
            ui.data_mut(|data| data.insert_temp(has_changed, near.is_none()));
        } else if is_down && response.drag_delta().x != 0.0 {
            move_stop(stops, selected, offset);
            ui.data_mut(|data| data.insert_temp(has_changed, true));
        }
        let has_changed = ui.data(|data| data.get_temp(has_changed)).unwrap_or(false);
        result = has_changed.then_some(!is_down);
    }
    let steps = arrow_keys(ui, &response);
    if steps.y != 0.0 {
        let last = stops.len() - 1;
        *selected = selected.saturating_add_signed(steps.y as isize).min(last);
    }
    if steps.x != 0.0 {
        let offset = (stops[*selected].offset + steps.x / 100.0).clamp(0.0, 1.0);
        move_stop(stops, selected, offset);
        result = Some(true);
    }
    let is_delete = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
    if response.has_focus() && [Key::Delete, Key::Backspace].into_iter().any(is_delete) {
        // One color alone is no gradient.
        if stops.len() > 2 {
            stops.remove(*selected);
            *selected = selected.saturating_sub(1);
            result = Some(true);
        }
    }

    checkerboard(ui, theme, rect);
    gradient(ui, rect, track, stops);
    paint::ring(ui, theme, rect, response.has_focus());
    for (index, stop) in stops.iter().enumerate() {
        let size = vec2(HANDLE_WIDTH, HEIGHT + 4.0);
        let handle = Rect::from_center_size(pos2(x(stop.offset), rect.center().y), size);
        let [red, green, blue, _] = stop.color;
        let outer = Stroke::new(1.0, theme.surface_app);
        ui.painter()
            .rect_filled(handle, 0.0, color32([red, green, blue, 1.0]));
        let ring = match index == *selected {
            true => Stroke::new(2.0, theme.accent_line),
            false => Stroke::new(1.0, theme.text_primary),
        };
        let painter = ui.painter();
        painter.rect_stroke(handle, 0.0, ring, egui::StrokeKind::Inside);
        painter.rect_stroke(handle, 0.0, outer, egui::StrokeKind::Outside);
    }
    result
}

/// The stops stay sorted, and the moved one stays selected.
fn move_stop(stops: &mut Vec<ColorStop>, selected: &mut usize, offset: f32) {
    let stop = ColorStop {
        offset,
        ..stops.remove(*selected)
    };
    let before = stops.partition_point(|other| other.offset < offset);
    let after = stops.partition_point(|other| other.offset <= offset);
    // Between stops at the same place, it keeps its side.
    *selected = (*selected).clamp(before, after);
    stops.insert(*selected, stop);
}

/// The color between two stops.
fn color_at(stops: &[ColorStop], offset: f32) -> Rgba {
    let next = stops.partition_point(|stop| stop.offset <= offset);
    match (next.checked_sub(1).map(|last| stops[last]), stops.get(next)) {
        (Some(last), Some(next)) => {
            let share = (offset - last.offset) / (next.offset - last.offset);
            std::array::from_fn(|part| lerp(last.color[part]..=next.color[part], share))
        }
        (Some(only), None) => only.color,
        (None, Some(only)) => only.color,
        (None, None) => [0.0, 0.0, 0.0, 1.0],
    }
}

/// Fills `rect` from left to right. The first stop can be right of its edge.
pub(crate) fn gradient(ui: &Ui, rect: Rect, track: Rect, stops: &[ColorStop]) {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return;
    };
    let x = |offset: f32| lerp(track.x_range(), offset);
    let mut mesh = Mesh::default();
    let mut part = |left: f32, right: f32, from: Color32, to: Color32| {
        let part = Rect::from_x_y_ranges(left..=right, rect.y_range());
        quad(&mut mesh, part, [from, to, to, from]);
    };
    let (start, end) = (color32(first.color), color32(last.color));
    part(rect.left(), x(first.offset), start, start);
    for pair in stops.windows(2) {
        let [from, to] = [pair[0], pair[1]];
        let colors = (color32(from.color), color32(to.color));
        part(x(from.offset), x(to.offset), colors.0, colors.1);
    }
    part(x(last.offset), rect.right(), end, end);
    ui.painter().add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Screen, pointer};
    use crate::tokens::DARK;
    use egui::Event;

    fn stops(offsets: &[f32]) -> Vec<ColorStop> {
        let stop = |offset: &f32| ColorStop {
            offset: *offset,
            color: [*offset, 0.0, 0.0, 1.0],
        };
        offsets.iter().map(stop).collect()
    }

    #[test]
    fn a_new_stop_has_the_color_of_its_place() {
        let color = |offset| color_at(&stops(&[0.2, 0.6]), offset)[0];
        assert_eq!([color(0.0), color(0.9)], [0.2, 0.6]);
        assert!((color(0.4) - 0.4).abs() < 1e-6);
        assert_eq!(color_at(&stops(&[0.5, 0.5]), 0.5)[0], 0.5);
    }

    #[test]
    fn stops_can_pass_each_other() {
        let mut list = stops(&[0.0, 0.5, 1.0]);
        let mut selected = 0;
        move_stop(&mut list, &mut selected, 0.7);
        assert_eq!(selected, 1);
        assert_eq!(
            list.iter().map(|stop| stop.offset).collect::<Vec<_>>(),
            [0.5, 0.7, 1.0]
        );
    }

    #[test]
    fn stops_with_the_mouse_and_the_keyboard() {
        let mut list = stops(&[0.0, 1.0]);
        let mut selected = 0;
        let mut edits = vec![];
        let mut show = |ui: &mut Ui| {
            edits.extend(gradient_bar(ui, &DARK, &mut list, &mut selected));
        };
        let mut screen = Screen::new();
        screen.frame(vec![], &mut show);
        let (middle, right) = (pos2(120.0, 18.0), pos2(150.0, 18.0));
        screen.frame(vec![Event::PointerMoved(middle)], &mut show);
        screen.frame(vec![pointer(middle, true)], &mut show);
        screen.frame(vec![Event::PointerMoved(right)], &mut show);
        screen.frame(vec![pointer(right, false)], &mut show);
        assert_eq!(edits, [false, false, true]);
        assert_eq!((list.len(), selected), (3, 1));
        assert!(list[1].offset > 0.6);

        let mut show = |ui: &mut Ui| {
            gradient_bar(ui, &DARK, &mut list, &mut selected);
        };
        screen.press(Key::ArrowDown, &mut show);
        screen.press(Key::ArrowLeft, &mut show);
        screen.press(Key::Delete, &mut show);
        screen.press(Key::Delete, &mut show);
        assert_eq!((list.len(), selected), (2, 1));
        assert_eq!(list[0].offset, 0.0);
    }
}
