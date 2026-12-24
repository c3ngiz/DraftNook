//! How the next screen appears: the kind, the time and the curve.

use draftnook_doc::{Action, Easing, Node, Prop, Side, Transition, TransitionKind};
use draftnook_editor::{Edit, Layers};
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{Theme, dropdown, text_field};
use eframe::egui::{Sense, Stroke, Ui, vec2};

use super::Number;
use crate::inspector::prototype::kind;

pub(super) const KINDS: [(TransitionKind, &str); 6] = [
    (TransitionKind::Instant, "Instant"),
    (TransitionKind::Dissolve, "Dissolve"),
    (TransitionKind::Move, "Move in"),
    (TransitionKind::Push, "Push"),
    (TransitionKind::Slide, "Slide in"),
    (TransitionKind::Smart, "Smart animate"),
];

const SIDES: [(Side, &str); 4] = [
    (Side::Right, "From the right"),
    (Side::Left, "From the left"),
    (Side::Bottom, "From below"),
    (Side::Top, "From above"),
];

/// For the action that scrolls.
pub(super) const WAYS: [(TransitionKind, &str); 2] = [
    (TransitionKind::Instant, "Instant"),
    (TransitionKind::Move, "Animate"),
];

/// For the action that changes an instance.
pub(super) const CHANGES: [(TransitionKind, &str); 3] = [
    (TransitionKind::Instant, "Instant"),
    (TransitionKind::Dissolve, "Dissolve"),
    (TransitionKind::Smart, "Smart animate"),
];

const EASINGS: [(Easing, &str); 6] = [
    (Easing::Linear, "Linear"),
    (Easing::In, "Ease in"),
    (Easing::Out, "Ease out"),
    (Easing::InOut, "Ease in and out"),
    // The same as "ease" in CSS.
    (Easing::Curve([0.25, 0.1, 0.25, 1.0]), "Own curve"),
    (Easing::Spring(0.4), "Spring"),
];

/// The height of the preview of an easing, in points.
pub(super) const PREVIEW_HEIGHT: f32 = 56.0;

/// `place` is the position of the interaction in its layer, and of the action in it.
pub(super) fn transition_rows(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    transition: &mut Transition,
    place: [usize; 2],
    kinds: &[(TransitionKind, &str)],
) -> Option<Edit> {
    let mut chosen = Some(transition.kind);
    if dropdown(ui, theme, "Transition", &mut chosen, kinds) {
        transition.kind = chosen.unwrap_or(transition.kind);
    }
    if transition.kind == TransitionKind::Instant {
        return None;
    }
    if transition.kind.has_side() && kinds.len() == KINDS.len() {
        let mut from = Some(transition.from);
        if dropdown(ui, theme, "Side", &mut from, &SIDES) {
            transition.from = from.unwrap_or(transition.from);
        }
    }
    kind(ui, theme, "Easing", &mut transition.easing, &EASINGS);
    if let Easing::Curve(handles) = &mut transition.easing {
        let mut typed = handles.map(|value| value.to_string()).join(", ");
        text_field(ui, theme, "Curve, like in CSS", &mut typed, None);
        // What is no curve is forgotten, and the field shows the old one again.
        *handles = curve(&typed).unwrap_or(*handles);
    }
    let bounce = matches!(transition.easing, Easing::Spring(_)).then(|| {
        let bounce = Number {
            label: "Bounce",
            range: 0.0..=100.0,
            unit: "%",
        };
        let get = |transition: &Transition| match transition.easing {
            Easing::Spring(bounce) => bounce * 100.0,
            _ => 0.0,
        };
        let set = |transition: &mut Transition, bounce| {
            transition.easing = Easing::Spring(bounce / 100.0);
        };
        transition_number(ui, theme, layers, bounce, place, get, set)
    });
    let duration = Number {
        label: "Duration",
        range: 0.0..=60_000.0,
        unit: "ms",
    };
    let get = |transition: &Transition| transition.duration;
    let set = |transition: &mut Transition, time| transition.duration = time;
    let duration = transition_number(ui, theme, layers, duration, place, get, set);
    preview(ui, theme, transition.easing);
    bounce.flatten().or(duration)
}

fn transition_number(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    number: Number,
    [interaction, action]: [usize; 2],
    get: impl Fn(&Transition) -> f64,
    set: impl Fn(&mut Transition, f64),
) -> Option<Edit> {
    let read = |node: &Node| {
        let interaction = node.interactions.get(interaction)?;
        let actions = interaction.all_actions();
        actions.get(action)?.transition().map(&get)
    };
    number.show(
        ui,
        theme,
        layers,
        |node| read(node).unwrap_or_default(),
        |node, value| {
            let mut interactions = node.interactions.clone();
            let entry = interactions.get_mut(interaction);
            let action = entry.and_then(|entry| entry.action_mut(action));
            if let Some(transition) = action.and_then(Action::transition_mut) {
                set(transition, value);
            }
            vec![Prop::Interactions(interactions)]
        },
    )
}

/// Reads four numbers, like "0.25, 0.1, 0.25, 1".
pub(super) fn curve(text: &str) -> Option<[f64; 4]> {
    let numbers = text.split(',').map(|part| part.trim().parse::<f64>());
    let numbers: Vec<_> = numbers.collect::<Result<_, _>>().ok()?;
    let [x1, y1, x2, y2] = numbers.try_into().ok()?;
    let is_valid = [x1, x2].iter().all(|x| (0.0..=1.0).contains(x))
        && [y1, y2].iter().all(|y| (-10.0..=10.0).contains(y));
    is_valid.then_some([x1, y1, x2, y2])
}

/// The way over time: to the right is later, and up is further.
pub(super) fn preview(ui: &mut Ui, theme: &Theme, easing: Easing) {
    let size = vec2(ui.available_width(), PREVIEW_HEIGHT);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().with_clip_rect(area);
    painter.rect_filled(area, radius::CONTROL, theme.surface_field);
    // Room for a spring that moves too far.
    let inside = area.shrink2(vec2(space::S, PREVIEW_HEIGHT / 4.0));
    let end = Stroke::new(1.0, theme.border_strong);
    painter.hline(inside.x_range(), inside.top(), end);
    let points = (0..=60).map(|step| {
        let time = f64::from(step) / 60.0;
        let done = easing.at(time) as f32;
        inside.left_bottom() + vec2(time as f32 * inside.width(), -done * inside.height())
    });
    painter.line(points.collect(), Stroke::new(2.0, theme.accent_line));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_needs_four_possible_numbers() {
        assert_eq!(curve("0.25,0.1, 0.25 ,1"), Some([0.25, 0.1, 0.25, 1.0]));
        for wrong in ["", "1, 2, 3", "0, 0, 2, 1", "0, NaN, 1, 1", "a, b, c, d"] {
            assert_eq!(curve(wrong), None, "{wrong}");
        }
    }
}
