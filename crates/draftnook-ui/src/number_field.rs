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

/// What the user did with a number. The field does not know the layers behind it, so it
/// only says what should happen to their values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberEdit {
    pub change: NumberChange,
    /// False while the label is being dragged, so more changes will follow. Show the new
    /// value, but do not record an undo step yet.
    pub done: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumberChange {
    Set(f64),
    /// In addition to the value before the drag. Different values stay different.
    Add(f64),
}

impl NumberChange {
    /// The new value, limited to the range and to two decimals.
    pub fn apply(self, old: f64, range: &RangeInclusive<f64>) -> f64 {
        let new = match self {
            Self::Set(new) => new,
            // Not even rounded, because nothing should change.
            Self::Add(0.0) => return old,
            Self::Add(distance) => old + distance,
        };
        round(new).clamp(*range.start(), *range.end())
    }
}

/// `label` is visible, is what screen readers say, and must be unique within `ui`.
/// `value` is `None` for several different values. `unit` is shown behind the number and
/// may be empty.
pub fn number_field(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    value: Option<f64>,
    unit: &str,
) -> Option<NumberEdit> {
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
    let dragged = drag_label(ui, id.with("label"), label_rect);

    let steps = arrow_steps(ui, id);
    let mut input_rect = rect;
    input_rect.min.x += label_width;
    input_rect.max.x -= unit_width;
    let mut text = value.map(format).unwrap_or_default();
    let result = text_input(ui, theme, id, label, &mut text, input_rect);
    let has_focus = ui.memory(|memory| memory.has_focus(id));
    if value.is_none() && !has_focus {
        let position = input_rect.left_center() + vec2(space::S, 0.0);
        let font = fonts::regular(fonts::size::BODY);
        ui.painter().text(
            position,
            Align2::LEFT_CENTER,
            "Mixed",
            font,
            theme.text_muted,
        );
    }
    paint::ring(ui, theme, rect, has_focus);

    let done = |change| Some(NumberEdit { change, done: true });
    if steps != 0.0 {
        // Continue from what was typed so far. Without it, the field shows the new value
        // in the next frame.
        let draft = ui.data_mut(|data| data.remove_temp::<String>(id));
        return match draft.and_then(|text| parse(&text, unit)) {
            Some(start) => done(NumberChange::Set(start + steps)),
            None => done(NumberChange::Add(steps)),
        };
    }
    if result == FieldResult::Committed {
        // A text that is not a number brings the old value back.
        return done(NumberChange::Set(parse(&text, unit)?));
    }
    dragged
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

fn drag_label(ui: &Ui, id: Id, rect: Rect) -> Option<NumberEdit> {
    // DRAG alone, because Tab should reach the number and not stop at its label.
    let response = ui
        .interact(rect, id, Sense::DRAG)
        .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
    if response.drag_stopped() {
        // egui has forgotten the distance by now.
        let distance = ui.data_mut(|data| data.remove_temp::<f64>(id))?;
        return Some(NumberEdit {
            change: NumberChange::Add(distance),
            done: true,
        });
    }
    let pixels = response.total_drag_delta()?.x.round();
    let step = if ui.input(|input| input.modifiers.shift) {
        LARGE_STEP
    } else {
        1.0
    };
    // Counting from the start adds up no rounding errors.
    let distance = f64::from(pixels) * step;
    ui.data_mut(|data| data.insert_temp(id, distance));
    Some(NumberEdit {
        change: NumberChange::Add(distance),
        done: false,
    })
}

/// The steps that the arrow keys ask for while the field has the focus.
fn arrow_steps(ui: &Ui, id: Id) -> f64 {
    if !ui.memory(|memory| memory.has_focus(id)) {
        return 0.0;
    }
    ui.input_mut(|input| {
        let mut count = |modifiers, key| input.count_and_consume_key(modifiers, key) as f64;
        let large = count(Modifiers::SHIFT, Key::ArrowUp) - count(Modifiers::SHIFT, Key::ArrowDown);
        let small = count(Modifiers::NONE, Key::ArrowUp) - count(Modifiers::NONE, Key::ArrowDown);
        large * LARGE_STEP + small
    })
}

fn parse(text: &str, unit: &str) -> Option<f64> {
    let text = text.trim();
    evaluate(text.strip_suffix(unit).unwrap_or(text)).ok()
}

fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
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
    use NumberChange::{Add, Set};
    use egui::{Event, pos2};

    const RANGE: RangeInclusive<f64> = 0.0..=100.0;

    /// Shows a field, runs the steps, and returns every edit. Like in the app, the value
    /// changes when an edit is done.
    fn run(
        mut value: Option<f64>,
        steps: impl FnOnce(&mut Screen, &mut dyn FnMut(&mut Ui)),
    ) -> (Option<f64>, Vec<NumberEdit>) {
        let mut edits = vec![];
        let mut show = |ui: &mut Ui| {
            if let Some(edit) = number_field(ui, &DARK, "W", value, "px") {
                if edit.done {
                    value = value.map(|old| edit.change.apply(old, &RANGE));
                }
                edits.push(edit);
            }
        };
        let mut screen = Screen::new();
        screen.frame(vec![], &mut show);
        steps(&mut screen, &mut show);
        screen.frame(vec![], &mut show);
        (value, edits)
    }

    fn done(change: NumberChange) -> NumberEdit {
        NumberEdit { change, done: true }
    }

    fn type_text(text: &str) -> (Option<f64>, usize) {
        let (value, edits) = run(Some(10.0), |screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.frame(vec![Event::Text(text.to_owned())], &mut show);
            screen.press(Key::Enter, &mut show);
        });
        (value, edits.len())
    }

    #[test]
    fn typing_calculates_and_limits() {
        assert_eq!(type_text("120 / 4"), (Some(30.0), 1));
        assert_eq!(type_text("12,345 px"), (Some(12.35), 1));
        assert_eq!(type_text("500"), (Some(100.0), 1));
        assert_eq!(type_text("-1"), (Some(0.0), 1));
        assert_eq!(type_text("wide"), (Some(10.0), 0));
        assert_eq!(type_text("5 * 2"), (Some(10.0), 1));
    }

    #[test]
    fn arrows_step_and_leaving_adds_nothing() {
        let (value, edits) = run(Some(10.0), |screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.press(Key::ArrowUp, &mut show);
            screen.press_with(Modifiers::SHIFT, Key::ArrowUp, &mut show);
            screen.press(Key::ArrowDown, &mut show);
            screen.press(Key::Enter, &mut show);
        });
        assert_eq!(value, Some(20.0));
        assert_eq!(edits, [done(Set(11.0)), done(Set(21.0)), done(Set(20.0))]);
    }

    #[test]
    fn arrows_continue_from_the_typed_number() {
        let (value, _) = run(Some(10.0), |screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.frame(vec![Event::Text("50px".to_owned())], &mut show);
            screen.press(Key::ArrowUp, &mut show);
        });
        assert_eq!(value, Some(51.0));
    }

    #[test]
    fn different_values_can_be_moved_or_replaced() {
        let (_, edits) = run(None, |screen, mut show| {
            screen.press(Key::Tab, &mut show);
            screen.press(Key::ArrowUp, &mut show);
            screen.frame(vec![Event::Text("5".to_owned())], &mut show);
            screen.press(Key::Enter, &mut show);
        });
        assert_eq!(edits, [done(Add(1.0)), done(Set(5.0))]);
    }

    #[test]
    fn a_drag_is_done_once_at_the_end() {
        let (value, edits) = run(Some(10.0), |screen, mut show| {
            let start = pos2(16.0, 20.0);
            screen.frame(vec![Event::PointerMoved(start)], &mut show);
            screen.frame(vec![pointer(start, true)], &mut show);
            for x in [30.0, 40.0] {
                screen.frame(vec![Event::PointerMoved(pos2(x, 20.0))], &mut show);
            }
            screen.frame(vec![pointer(pos2(40.0, 20.0), false)], &mut show);
        });
        assert_eq!(value, Some(34.0));
        assert_eq!(edits.iter().filter(|edit| edit.done).count(), 1);
        assert_eq!(edits.last(), Some(&done(Add(24.0))));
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
