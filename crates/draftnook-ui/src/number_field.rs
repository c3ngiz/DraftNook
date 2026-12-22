//! A field for numbers: type math, use the arrow keys, or drag the label.

use std::ops::RangeInclusive;

use egui::{Align2, CursorIcon, Id, Key, Modifiers, Rect, Sense, Ui, vec2};

use crate::expression::evaluate;
use crate::fonts;
use crate::paint;
use crate::text_field::{FieldResult, text_input};
use crate::tokens::{Theme, height, space};

/// Shift makes every step this much larger.
const LARGE_STEP: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberResult {
    Unchanged,
    /// The label is being dragged, so more changes will follow. Show the new value,
    /// but do not record an undo step yet.
    Changing,
    /// The change is complete. This is one undo step.
    Committed,
}

/// `label` is visible, is what screen readers say, and must be unique within `ui`.
/// `unit` is shown behind the number and may be empty.
pub fn number_field(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    unit: &str,
) -> NumberResult {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let id = ui.make_persistent_id(label);

    let hovered = ui.is_enabled() && ui.rect_contains_pointer(rect);
    let outline = paint::hover_outline(theme, hovered);
    paint::frame(ui, rect, theme.surface_field, outline);
    let label_width = side_text(ui, theme, rect, Align2::LEFT_CENTER, label);
    let unit_width = side_text(ui, theme, rect, Align2::RIGHT_CENTER, unit);

    let mut label_rect = rect;
    label_rect.set_width(label_width);
    let mut result = drag_label(ui, id.with("label"), label_rect, value, &range);

    if step_with_arrows(ui, id, value, &range, unit) {
        result = NumberResult::Committed;
    }

    let mut input_rect = rect;
    input_rect.min.x += label_width;
    input_rect.max.x -= unit_width;
    let mut text = format(*value);
    if text_input(ui, theme, id, label, &mut text, input_rect) == FieldResult::Committed
        // A text that is not a number brings the old value back.
        && let Some(new) = parse(&text, unit)
        && set(value, new, &range)
    {
        result = NumberResult::Committed;
    }
    paint::focus_ring(ui, theme, rect, ui.memory(|memory| memory.has_focus(id)));
    result
}

/// Draws the label or the unit and returns the width it needs.
fn side_text(ui: &Ui, theme: &Theme, rect: Rect, align: Align2, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let area = rect.shrink2(vec2(space::S, 0.0));
    let position = align.pos_in_rect(&area);
    let font = fonts::regular(fonts::size::LABEL);
    let drawn = ui
        .painter()
        .text(position, align, text, font, theme.text_muted);
    drawn.width() + space::S
}

fn drag_label(
    ui: &Ui,
    id: Id,
    rect: Rect,
    value: &mut f64,
    range: &RangeInclusive<f64>,
) -> NumberResult {
    // DRAG alone, because Tab should reach the number and not stop at its label.
    let response = ui
        .interact(rect, id, Sense::DRAG)
        .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
    if response.drag_started() {
        ui.data_mut(|data| data.insert_temp(id, *value));
    }
    let Some(start) = ui.data(|data| data.get_temp::<f64>(id)) else {
        return NumberResult::Unchanged;
    };
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove_temp::<f64>(id));
        return if *value == start {
            NumberResult::Unchanged
        } else {
            NumberResult::Committed
        };
    }
    // Counting from the start adds up no rounding errors.
    let distance = response.total_drag_delta().unwrap_or_default().x.round();
    let step = if ui.input(|input| input.modifiers.shift) {
        LARGE_STEP
    } else {
        1.0
    };
    if distance != 0.0 && set(value, start + f64::from(distance) * step, range) {
        NumberResult::Changing
    } else {
        NumberResult::Unchanged
    }
}

fn step_with_arrows(
    ui: &Ui,
    id: Id,
    value: &mut f64,
    range: &RangeInclusive<f64>,
    unit: &str,
) -> bool {
    if !ui.memory(|memory| memory.has_focus(id)) {
        return false;
    }
    let steps = ui.input_mut(|input| {
        let mut count = |modifiers, key| input.count_and_consume_key(modifiers, key) as f64;
        let large = count(Modifiers::SHIFT, Key::ArrowUp) - count(Modifiers::SHIFT, Key::ArrowDown);
        let small = count(Modifiers::NONE, Key::ArrowUp) - count(Modifiers::NONE, Key::ArrowDown);
        large * LARGE_STEP + small
    });
    if steps == 0.0 {
        return false;
    }
    // Continue from what was typed so far, not from the value before typing.
    let draft = ui.data(|data| data.get_temp::<String>(id));
    let start = draft.and_then(|text| parse(&text, unit)).unwrap_or(*value);
    let changed = set(value, start + steps, range);
    ui.data_mut(|data| data.insert_temp(id, format(*value)));
    changed
}

fn parse(text: &str, unit: &str) -> Option<f64> {
    let text = text.trim();
    evaluate(text.strip_suffix(unit).unwrap_or(text)).ok()
}

/// Stores the number, limited to the range and to two decimals. Returns whether the
/// value is different now.
fn set(value: &mut f64, new: f64, range: &RangeInclusive<f64>) -> bool {
    let rounded = (new * 100.0).round() / 100.0;
    let new = rounded.clamp(*range.start(), *range.end());
    let changed = new != *value;
    *value = new;
    changed
}

fn format(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Screen, pointer};
    use crate::tokens::DARK;
    use egui::{Event, pos2};

    /// Shows a field with the value 10 and the range 0 to 100, runs the steps, and
    /// returns the value and every result except `Unchanged`.
    fn run(steps: impl FnOnce(&mut Screen, &mut dyn FnMut(&mut Ui))) -> (f64, Vec<NumberResult>) {
        let mut value = 10.0;
        let mut results = vec![];
        let mut show = |ui: &mut Ui| {
            let result = number_field(ui, &DARK, "W", &mut value, 0.0..=100.0, "px");
            if result != NumberResult::Unchanged {
                results.push(result);
            }
        };
        let mut screen = Screen::new();
        screen.frame(vec![], &mut show);
        steps(&mut screen, &mut show);
        screen.frame(vec![], &mut show);
        (value, results)
    }

    fn type_text(text: &str) -> (f64, Vec<NumberResult>) {
        run(|screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.frame(vec![Event::Text(text.to_owned())], &mut show);
            screen.press(Key::Enter, &mut show);
        })
    }

    #[test]
    fn typing_calculates_and_limits() {
        use NumberResult::Committed;
        assert_eq!(type_text("120 / 4"), (30.0, vec![Committed]));
        assert_eq!(type_text("12,345 px"), (12.35, vec![Committed]));
        assert_eq!(type_text("500"), (100.0, vec![Committed]));
        assert_eq!(type_text("-1"), (0.0, vec![Committed]));
        assert_eq!(type_text("wide"), (10.0, vec![]));
        assert_eq!(type_text("5 * 2"), (10.0, vec![]));
    }

    #[test]
    fn arrows_step_and_leaving_adds_nothing() {
        let (value, results) = run(|screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.press(Key::ArrowUp, &mut show);
            screen.press_with(Modifiers::SHIFT, Key::ArrowUp, &mut show);
            screen.press(Key::ArrowDown, &mut show);
            screen.press(Key::Enter, &mut show);
        });
        assert_eq!((value, results), (20.0, vec![NumberResult::Committed; 3]));
    }

    #[test]
    fn arrows_continue_from_the_typed_number() {
        let (value, _) = run(|screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.frame(vec![Event::Text("50px".to_owned())], &mut show);
            screen.press(Key::ArrowUp, &mut show);
        });
        assert_eq!(value, 51.0);
    }

    #[test]
    fn a_drag_commits_once_at_the_end() {
        let (value, results) = run(|screen, mut show| {
            let start = pos2(16.0, 20.0);
            screen.frame(vec![Event::PointerMoved(start)], &mut show);
            screen.frame(vec![pointer(start, true)], &mut show);
            for x in [30.0, 40.0] {
                screen.frame(vec![Event::PointerMoved(pos2(x, 20.0))], &mut show);
            }
            screen.frame(vec![pointer(pos2(40.0, 20.0), false)], &mut show);
        });
        use NumberResult::{Changing, Committed};
        assert_eq!(
            (value, results),
            (34.0, vec![Changing, Changing, Committed])
        );
    }

    #[test]
    fn numbers_are_short() {
        let cases = [
            (10.0, "10"),
            (0.5, "0.5"),
            (100.0 / 3.0, "33.33"),
            (-0.001, "0"),
        ];
        for (value, expected) in cases {
            assert_eq!(format(value), expected);
        }
    }
}
