//! Choosing a color with the mouse, the arrow keys, or by typing.

use egui::epaint::Mesh;
use egui::{
    Align2, Color32, Id, Key, Modifiers, Popup, PopupCloseBehavior, Rect, RectAlign, Response,
    RichText, Role, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, lerp, vec2,
};

use crate::color::{Hsb, Rgba, to_hex};
use crate::color_fields::color_fields;
use crate::fonts::{self, Icon};
use crate::gradient_bar::{ColorStop, gradient};
use crate::paint;
use crate::tokens::{Theme, height, space};
use crate::{ButtonKind, button, eyedropper};

pub(crate) const WIDTH: f32 = 224.0;
const AREA_HEIGHT: f32 = 144.0;
const TRACK_HEIGHT: f32 = 14.0;
const HANDLE_RADIUS: f32 = 6.0;
const USED_SIZE: f32 = 20.0;
/// Three rows. The most frequent colors come first.
const MAX_USED: usize = 27;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorEdit {
    pub color: Rgba,
    /// False while the pointer still drags.
    pub done: bool,
}

/// A small field with the color, which opens the picker. `None` stands for several
/// different colors. `used` are colors to choose from.
pub fn color_button(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    color: Option<Rgba>,
    used: &[Rgba],
) -> Option<ColorEdit> {
    let stops = color.map(|color| ColorStop { offset: 0.0, color });
    let old = color.unwrap_or([0.5, 0.5, 0.5, 1.0]);
    let (edit, picked) = paint_button(ui, theme, name, stops.as_slice(), |ui, button| {
        color_choice(ui, theme, Some(button), old, used)
    });
    let picked = picked.map(|color| ColorEdit { color, done: true });
    picked.or(edit)
}

/// A small field with a color or a gradient, which opens `content`. Also returns the
/// color that was picked from the canvas for this button, see `color_choice`.
pub fn paint_button<R>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    stops: &[ColorStop],
    content: impl FnOnce(&mut Ui, Id) -> Option<R>,
) -> (Option<R>, Option<Rgba>) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(height::CONTROL), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    paint::control(ui, theme, &response, theme.surface_field);
    swatch(ui, theme, rect.shrink(space::XS), stops);

    let popup = Popup::menu(&response)
        .align(RectAlign::LEFT_START)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(space::L);
    let shown = popup.show(|ui| content(ui, response.id));
    let picked = eyedropper::take(ui.ctx(), response.id);
    (shown.and_then(|shown| shown.inner), picked)
}

/// Everything to choose a color with. `button_id` belongs to the one that gets a color from the
/// canvas, because this closes until then. Without it, there is no canvas to pick from.
pub fn color_choice(
    ui: &mut Ui,
    theme: &Theme,
    button_id: Option<Id>,
    color: Rgba,
    used: &[Rgba],
) -> Option<ColorEdit> {
    let edit = color_picker(ui, theme, color);
    if button_id.is_some() && button(ui, theme, "Pick from canvas", ButtonKind::Secondary).clicked()
    {
        eyedropper::start_for(ui.ctx(), button_id);
        ui.close();
    }
    edit.or(used_colors(ui, theme, used))
}

fn used_colors(ui: &mut Ui, theme: &Theme, used: &[Rgba]) -> Option<ColorEdit> {
    if used.is_empty() {
        return None;
    }
    ui.label(RichText::new("On this page").color(theme.text_muted));
    ui.set_max_width(WIDTH);
    let used = used.iter().take(MAX_USED);
    let named: Vec<_> = used.map(|color| (to_hex(*color), *color)).collect();
    let color = color_swatches(ui, theme, &named, None)?;
    Some(ColorEdit { color, done: true })
}

/// Small fields with colors to choose from, in as many rows as needed. `selected` gets a
/// thicker border.
pub fn color_swatches(
    ui: &mut Ui,
    theme: &Theme,
    colors: &[(impl AsRef<str>, Rgba)],
    selected: Option<Rgba>,
) -> Option<Rgba> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(space::XS);
        for (name, color) in colors {
            let name = name.as_ref();
            let is_selected = selected.is_some_and(|other| to_hex(other) == to_hex(*color));
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(USED_SIZE), Sense::click());
            response.widget_info(|| {
                WidgetInfo::selected(Role::Button, ui.is_enabled(), is_selected, name)
            });
            let stop = ColorStop {
                offset: 0.0,
                color: *color,
            };
            swatch(ui, theme, rect, &[stop]);
            if is_selected {
                let line = Stroke::new(2.0, theme.accent);
                ui.painter()
                    .rect_stroke(rect, 0.0, line, StrokeKind::Outside);
            }
            paint::ring(ui, theme, rect, response.has_focus());
            if response.on_hover_text(name).clicked() {
                chosen = Some(*color);
            }
        }
    });
    chosen
}

/// Shows a color or a gradient, on a pattern that makes transparency visible.
pub(crate) fn swatch(ui: &Ui, theme: &Theme, rect: Rect, stops: &[ColorStop]) {
    if stops.is_empty() {
        let font = fonts::icon_font(fonts::size::BODY);
        let icon = char::from(Icon::Minus);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            icon,
            font,
            theme.text_muted,
        );
    } else {
        checkerboard(ui, theme, rect);
        gradient(ui, rect, rect, stops);
    }
    let outline = Stroke::new(1.0, theme.border_strong);
    ui.painter()
        .rect_stroke(rect, 0.0, outline, StrokeKind::Inside);
}

fn color_picker(ui: &mut Ui, theme: &Theme, color: Rgba) -> Option<ColorEdit> {
    let [red, green, blue, alpha] = color;
    // Black and gray have no hue. Without remembering the last one, the handle of the
    // slider would jump to red.
    let id = ui.scope_id().with("last color");
    let last: Hsb = ui.data(|data| data.get_temp(id).unwrap_or_default());
    let is_same = |(a, b): (f32, f32)| (a - b).abs() < 0.5 / 255.0;
    let is_last = last
        .to_rgb()
        .into_iter()
        .zip([red, green, blue])
        .all(is_same);
    let old = if is_last {
        last
    } else {
        Hsb::from_rgb([red, green, blue])
    };

    let mut new = old;
    let mut new_alpha = alpha;
    let mut done = None;
    let mut react = |change: Option<bool>| done = change.or(done);
    react(tone_area(ui, theme, &mut new));
    react(hue_slider(ui, theme, &mut new.hue));
    react(alpha_slider(ui, theme, new, &mut new_alpha));

    let fields = Rect::from_min_size(ui.cursor().min, vec2(WIDTH, height::CONTROL));
    let fields = ui.scope_builder(UiBuilder::new().max_rect(fields), |ui| {
        color_fields(ui, theme, &mut new, &mut new_alpha)
    });
    let done = fields.inner.or(done);

    ui.data_mut(|data| data.insert_temp(id, new));
    let [red, green, blue] = new.to_rgb();
    Some(ColorEdit {
        color: [red, green, blue, new_alpha],
        done: done?,
    })
}

/// Saturation from left to right, brightness from bottom to top.
fn tone_area(ui: &mut Ui, theme: &Theme, color: &mut Hsb) -> Option<bool> {
    let (rect, response) = track(ui, AREA_HEIGHT);
    let hue = Hsb {
        saturation: 1.0,
        brightness: 1.0,
        ..*color
    };
    let hue = opaque(hue.to_rgb());
    // From white to the hue, and on top of that from nothing to black.
    let mut mesh = Mesh::default();
    quad(&mut mesh, rect, [Color32::WHITE, hue, hue, Color32::WHITE]);
    let clear = Color32::TRANSPARENT;
    quad(
        &mut mesh,
        rect,
        [clear, clear, Color32::BLACK, Color32::BLACK],
    );
    ui.painter().add(Shape::mesh(mesh));

    let mut place = vec2(color.saturation, 1.0 - color.brightness);
    let result = drag(ui, &response, "Saturation and brightness", &mut place);
    if result.is_some() {
        color.saturation = place.x;
        color.brightness = 1.0 - place.y;
    }
    handle(ui, theme, rect, place, opaque(color.to_rgb()), &response);
    result
}

fn hue_slider(ui: &mut Ui, theme: &Theme, hue: &mut f32) -> Option<bool> {
    let (rect, response) = track(ui, TRACK_HEIGHT);
    let color = |hue| {
        let color = Hsb {
            hue,
            saturation: 1.0,
            brightness: 1.0,
        };
        opaque(color.to_rgb())
    };
    let mut mesh = Mesh::default();
    for step in 0..6 {
        let x = |step: f32| lerp(rect.x_range(), step / 6.0);
        let part = Rect::from_x_y_ranges(x(step as f32)..=x(step as f32 + 1.0), rect.y_range());
        let (left, right) = (color(step as f32 * 60.0), color((step + 1) as f32 * 60.0));
        quad(&mut mesh, part, [left, right, right, left]);
    }
    ui.painter().add(Shape::mesh(mesh));

    let mut place = vec2(*hue / 360.0, 0.5);
    let result = drag(ui, &response, "Hue", &mut place);
    if result.is_some() {
        *hue = (place.x * 360.0).min(359.9);
    }
    handle(ui, theme, rect, place, color(*hue), &response);
    result
}

fn alpha_slider(ui: &mut Ui, theme: &Theme, color: Hsb, alpha: &mut f32) -> Option<bool> {
    let (rect, response) = track(ui, TRACK_HEIGHT);
    checkerboard(ui, theme, rect);
    let end = opaque(color.to_rgb());
    let mut mesh = Mesh::default();
    let clear = Color32::TRANSPARENT;
    quad(&mut mesh, rect, [clear, end, end, clear]);
    ui.painter().add(Shape::mesh(mesh));

    let mut place = vec2(*alpha, 0.5);
    let result = drag(ui, &response, "Opacity", &mut place);
    if result.is_some() {
        *alpha = (place.x * 100.0).round() / 100.0;
    }
    handle(ui, theme, rect, place, end, &response);
    result
}

fn track(ui: &mut Ui, height: f32) -> (Rect, Response) {
    ui.allocate_exact_size(vec2(WIDTH, height), Sense::click_and_drag())
}

/// Moves `place`, which goes from 0 to 1 in both directions. Returns `Some(false)` while
/// the pointer drags and `Some(true)` when a change is complete.
fn drag(ui: &Ui, response: &Response, name: &str, place: &mut Vec2) -> Option<bool> {
    let value = f64::from(place.x);
    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), value, name));
    if let Some(pointer) = response.interact_pointer_pos() {
        let rect = response.rect;
        *place = ((pointer - rect.min) / rect.size()).clamp(Vec2::ZERO, Vec2::splat(1.0));
        if response.is_pointer_button_down_on() {
            response.request_focus();
            return Some(false);
        }
        return Some(true);
    }
    let steps = arrow_keys(ui, response);
    if steps == Vec2::ZERO {
        return None;
    }
    *place = (*place + steps / 100.0).clamp(Vec2::ZERO, Vec2::splat(1.0));
    Some(true)
}

/// The arrow keys pressed while `response` has the focus: 1 per key, 10 with Shift. They
/// no longer do anything else, like moving the focus or a layer.
pub fn arrow_keys(ui: &Ui, response: &Response) -> Vec2 {
    if !response.has_focus() {
        return Vec2::ZERO;
    }
    ui.memory_mut(|memory| {
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        memory.set_focus_lock_filter(response.id, filter);
    });
    ui.input_mut(|input| {
        let mut count = |key| {
            // Shift first, because the search without it also finds keys with Shift.
            10.0 * input.count_and_consume_key(Modifiers::SHIFT, key) as f32
                + input.count_and_consume_key(Modifiers::NONE, key) as f32
        };
        vec2(
            count(Key::ArrowRight) - count(Key::ArrowLeft),
            count(Key::ArrowDown) - count(Key::ArrowUp),
        )
    })
}

fn handle(ui: &Ui, theme: &Theme, rect: Rect, place: Vec2, color: Color32, response: &Response) {
    let center = rect.min + place * rect.size();
    let painter = ui.painter();
    // Two rings, so one of them is visible on every color.
    painter.circle(
        center,
        HANDLE_RADIUS,
        color,
        Stroke::new(3.0, theme.surface_app),
    );
    painter.circle_stroke(center, HANDLE_RADIUS, Stroke::new(1.5, theme.text_primary));
    paint::ring(ui, theme, rect, response.has_focus());
}

/// The colors belong to the corners top left, top right, bottom right, bottom left.
pub(crate) fn quad(mesh: &mut Mesh, rect: Rect, colors: [Color32; 4]) {
    let first = mesh.vertices.len() as u32;
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    for (corner, color) in corners.into_iter().zip(colors) {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(first, first + 1, first + 2);
    mesh.add_triangle(first, first + 2, first + 3);
}

pub(crate) fn checkerboard(ui: &Ui, theme: &Theme, rect: Rect) {
    let size = 5.0;
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 0.0, theme.text_primary);
    let (columns, rows) = ((rect.width() / size) as u32, (rect.height() / size) as u32);
    for row in 0..=rows {
        for column in (row % 2..=columns).step_by(2) {
            let corner = rect.min + size * vec2(column as f32, row as f32);
            let square = Rect::from_min_size(corner, Vec2::splat(size));
            painter.rect_filled(square, 0.0, theme.text_muted);
        }
    }
}

fn opaque([red, green, blue]: [f32; 3]) -> Color32 {
    color32([red, green, blue, 1.0])
}

pub(crate) fn color32(color: Rgba) -> Color32 {
    let [red, green, blue, alpha] = color.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color32::from_rgba_unmultiplied(red, green, blue, alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Screen, pointer};
    use crate::tokens::DARK;
    use egui::{Event, pos2};

    /// Shows the picker, runs the steps, and returns the color and every edit.
    fn run(
        mut color: Rgba,
        steps: impl FnOnce(&mut Screen, &mut dyn FnMut(&mut Ui)),
    ) -> (Rgba, Vec<bool>) {
        let mut edits = vec![];
        let mut show = |ui: &mut Ui| {
            if let Some(edit) = color_picker(ui, &DARK, color) {
                color = edit.color;
                edits.push(edit.done);
            }
        };
        let mut screen = Screen::new();
        screen.frame(vec![], &mut show);
        steps(&mut screen, &mut show);
        (color, edits)
    }

    #[test]
    fn black_and_gray_keep_the_hue() {
        let blue = [0.0, 0.0, 1.0, 1.0];
        let (color, edits) = run(blue, |screen, mut show| {
            let (bottom, top) = (pos2(200.0, 140.0), pos2(200.0, 12.0));
            screen.frame(vec![Event::PointerMoved(top)], &mut show);
            screen.frame(vec![pointer(top, true)], &mut show);
            screen.frame(vec![Event::PointerMoved(bottom)], &mut show);
            screen.frame(vec![Event::PointerMoved(pos2(8.0, 150.0))], &mut show);
            screen.frame(vec![Event::PointerMoved(top)], &mut show);
            screen.frame(vec![pointer(top, false)], &mut show);
        });
        assert!(color[2] > 0.95 && color[0] < 0.3, "{color:?}");
        assert_eq!(edits.iter().filter(|done| **done).count(), 1);
    }

    #[test]
    fn invalid_hex_text_keeps_the_old_color() {
        for (text, expected, count) in [
            ("0F0", [0.0, 1.0, 0.0, 1.0], 1),
            ("red", [1.0, 0.0, 0.0, 1.0], 0),
        ] {
            let (color, edits) = run([1.0, 0.0, 0.0, 1.0], |screen, mut show| {
                // The area, two sliders, four formats, and then the text.
                for _ in 0..8 {
                    screen.press(Key::Tab, &mut show);
                }
                screen.frame(vec![Event::Text(text.to_owned())], &mut show);
                screen.press(Key::Enter, &mut show);
            });
            assert_eq!((color, edits.len()), (expected, count));
        }
    }

    #[test]
    fn works_with_the_keyboard() {
        let (color, edits) = run([1.0, 0.0, 0.0, 1.0], |screen, mut show| {
            for key in [Key::Tab, Key::ArrowDown, Key::Tab, Key::Tab] {
                screen.press(key, &mut show);
            }
            screen.press_with(Modifiers::SHIFT, Key::ArrowLeft, &mut show);
        });
        assert_eq!(
            color.map(|part| (part * 100.0).round()),
            [99.0, 0.0, 0.0, 90.0]
        );
        assert_eq!(edits, [true, true]);
    }
}
