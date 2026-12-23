//! How layers follow when the frame around them gets another size.

use draftnook_doc::{Constraint, Prop};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{Theme, dropdown, pair, pins};
use eframe::egui::Ui;

/// Only shown if it has an effect, so never together with the auto layout.
pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    if editor.is_structure_fixed() || !layers.all(|node| editor.has_constraints(node)) {
        return None;
    }
    let old = [0, 1].map(|axis| layers.common(|node| node.constraints[axis]));
    let mut new = old;
    let places = |ui: &mut Ui| {
        let is_attached = |axis: usize, side| {
            old[axis].is_some_and(|value| value == side || value == Constraint::Both)
        };
        // Top, right, bottom, left.
        let sides = [
            (1, Constraint::Start),
            (0, Constraint::End),
            (1, Constraint::End),
            (0, Constraint::Start),
        ];
        let mut attached = sides.map(|(axis, side)| is_attached(axis, side));
        let before = attached;
        pins(ui, theme, 2.0 * height::CONTROL + space::S, &mut attached);
        let [top, right, bottom, left] = attached;
        [(left, right), (top, bottom)].map(|(start, end)| match (start, end) {
            _ if attached == before => None,
            (true, true) => Some(Constraint::Both),
            (true, false) => Some(Constraint::Start),
            (false, true) => Some(Constraint::End),
            (false, false) => Some(Constraint::Center),
        })
    };
    let lists = |ui: &mut Ui| {
        for (axis, value) in new.iter_mut().enumerate() {
            let (name, [start, end, both]) = match axis {
                0 => ("Horizontal", ["Left", "Right", "Both sides"]),
                _ => ("Vertical", ["Top", "Bottom", "Both sides"]),
            };
            let options = [
                (Constraint::Start, start),
                (Constraint::End, end),
                (Constraint::Both, both),
                (Constraint::Center, "Center"),
                (Constraint::Scale, "Scale"),
            ];
            dropdown(ui, theme, name, value, &options);
        }
    };
    let (pinned, ()) = pair(ui, places, lists);
    // A click on one side changes only its own direction.
    for (axis, pinned) in pinned.into_iter().enumerate() {
        let is_center = |value| matches!(value, Some(Constraint::Center | Constraint::Scale));
        if pinned.is_some() && !(is_center(pinned) && is_center(old[axis])) {
            new[axis] = pinned;
        }
    }
    if new == old {
        return None;
    }
    let ops = layers.change(|node| {
        let [x, y] = node.constraints;
        let constraints = [new[0].unwrap_or(x), new[1].unwrap_or(y)];
        vec![Prop::Constraints(constraints)]
    });
    Some(Edit { ops, done: true })
}
