//! The prototype tab: where a prototype starts, and what happens in it.

use std::mem;

use draftnook_doc::{
    Action, Branch, Collection, CollectionId, Device, Easing, ExpressionError, Flow, Interaction,
    MAX_CONDITIONS, Mode, ModeId, Node, NodeId, Op, Overlay, OverlayPlace, Page, PageProp, Parent,
    Prop, Scroll, Side, Transition, TransitionKind, Trigger, WhenScrolled, web_link,
};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{ButtonKind, Theme, button, checkbox, dropdown, section, text_field};
use eframe::egui::{RichText, ScrollArea, Sense, Stroke, Ui, vec2};

mod actions;

use super::paints::list;
use super::{Number, named_row};
use crate::shortcuts;

const DEVICES: [(Device, &str); 4] = [
    (Device::None, "No device"),
    (Device::Phone, "Phone"),
    (Device::Tablet, "Tablet"),
    (Device::Laptop, "Laptop"),
];

const PLACES: [(OverlayPlace, &str); 6] = [
    (OverlayPlace::Center, "Center"),
    (OverlayPlace::Top, "Top"),
    (OverlayPlace::Bottom, "Bottom"),
    (OverlayPlace::Left, "Left"),
    (OverlayPlace::Right, "Right"),
    (OverlayPlace::Below, "Below the layer"),
];

const KINDS: [(TransitionKind, &str); 6] = [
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
const WAYS: [(TransitionKind, &str); 2] = [
    (TransitionKind::Instant, "Instant"),
    (TransitionKind::Move, "Animate"),
];

/// For the action that changes an instance.
const CHANGES: [(TransitionKind, &str); 3] = [
    (TransitionKind::Instant, "Instant"),
    (TransitionKind::Dissolve, "Dissolve"),
    (TransitionKind::Smart, "Smart animate"),
];

const SCROLLS: [(Scroll, &str); 4] = [
    (Scroll::None, "Content stays"),
    (Scroll::Vertical, "Scrolls up and down"),
    (Scroll::Horizontal, "Scrolls left and right"),
    (Scroll::Both, "Scrolls both ways"),
];

const WHEN_SCROLLED: [(WhenScrolled, &str); 3] = [
    (WhenScrolled::Moves, "Moves with its frame"),
    (WhenScrolled::Fixed, "Stays in its place"),
    (WhenScrolled::Sticks, "Sticks to the top"),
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
const PREVIEW_HEIGHT: f32 = 56.0;

pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<Edit> {
    let page = editor.shown().page(editor.page())?;
    let area = ScrollArea::vertical().id_salt(("prototype", editor.selection()));
    let edit = area.show(ui, |ui| {
        let layers = editor.layers();
        if layers.count() == 0 {
            return page_settings(ui, theme, editor, page);
        }
        let start = start_button(ui, theme, editor, page);
        let interactions = interactions(ui, theme, editor, &layers);
        start
            .or(interactions)
            .or(scrolling(ui, theme, editor, &layers))
    });
    edit.inner
}

fn set_page(page: &Page, prop: PageProp) -> Edit {
    let page = page.id;
    Edit {
        ops: vec![Op::SetPage { page, prop }],
        done: true,
    }
}

fn page_settings(ui: &mut Ui, theme: &Theme, editor: &Editor, page: &Page) -> Option<Edit> {
    let mut device = Some(page.device);
    let (_, changed) = section(ui, theme, "Device", None, |ui| {
        dropdown(ui, theme, "Device", &mut device, &DEVICES)
    });
    let device = device.filter(|_| changed);
    let screens = editor.document().screens(page.id);
    let options = names(editor, &screens, |start| start);
    let flows = list(
        ui,
        theme,
        "Starting points",
        Some(&page.flows),
        |_| {},
        |ui, flow: &Flow, _| {
            let mut new = flow.clone();
            text_field(ui, theme, "Name", &mut new.name, None);
            let mut start = Some(flow.start);
            if dropdown(ui, theme, "Starts at", &mut start, &options) {
                new.start = start.unwrap_or(flow.start);
            }
            if !screens.contains(&flow.start) {
                warn(ui, theme, "This screen is gone.");
            }
            (new != *flow).then_some((new, true))
        },
    );
    ui.weak("Select a layer to say what happens when it is clicked.");
    if let Some(device) = device {
        return Some(set_page(page, PageProp::Device(device)));
    }
    let (change, _) = flows?;
    let new = new_flow(page, *screens.first()?);
    let flows = change.apply(Some(page.flows.clone()), new);
    Some(set_page(page, PageProp::Flows(flows)))
}

fn new_flow(page: &Page, start: NodeId) -> Flow {
    Flow {
        name: format!("Flow {}", page.flows.len() + 1),
        start,
    }
}

/// Only for a single screen.
fn start_button(ui: &mut Ui, theme: &Theme, editor: &Editor, page: &Page) -> Option<Edit> {
    let [screen] = *editor.selection() else {
        return None;
    };
    if !editor.document().screens(page.id).contains(&screen) {
        return None;
    }
    let mut flows = page.flows.clone();
    flows.retain(|flow| flow.start != screen);
    let is_start = flows.len() < page.flows.len();
    let label = match is_start {
        true => "Remove starting point",
        false => "Add starting point",
    };
    if !button(ui, theme, label, ButtonKind::Secondary).clicked() {
        return None;
    }
    if !is_start {
        flows.push(new_flow(page, screen));
    }
    Some(set_page(page, PageProp::Flows(flows)))
}

fn interactions(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    let shown = layers.common(|node| node.interactions.clone());
    let mut numbers = None;
    let result = list(
        ui,
        theme,
        "Interactions",
        shown.as_deref(),
        |_| {},
        |ui, old, index| {
            let mut new = old.clone();
            trigger(ui, theme, &mut new.trigger);
            if let Trigger::Delay(_) = new.trigger {
                numbers = numbers.take().or(delay(ui, theme, layers, index));
            }
            let mut place = [index, 0];
            let edit = actions::show(ui, theme, editor, layers, &mut new.actions, &mut place, 0);
            numbers = numbers.take().or(edit);
            (new != *old).then_some((new, true))
        },
    );
    let document = editor.document();
    let mut selection = editor.selection().iter();
    let is_interactive = |id: &NodeId| {
        let component = document.instance(*id).map(|shown| shown.component);
        component.is_some_and(|id| document.interactions(id).next().is_some())
    };
    if selection.any(is_interactive) {
        ui.weak("Also does what its component does.");
    }
    let Some((change, done)) = result else {
        return numbers;
    };
    let new = Interaction {
        trigger: Trigger::Click,
        actions: vec![Action::Navigate {
            target: None,
            transition: Transition::default(),
        }],
    };
    let ops = layers.change(|node| {
        let old = shown.as_ref().map(|_| node.interactions.clone());
        vec![Prop::Interactions(change.clone().apply(old, new.clone()))]
    });
    Some(Edit { ops, done })
}

fn scrolling(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    let can_scroll = layers.all(Node::is_frame);
    // Only the layers directly inside of a frame can stay when it is scrolled.
    let is_inside = layers.all(|node| match node.parent {
        Parent::Node(parent) => {
            let parent = editor.document().node(parent);
            parent.is_some_and(Node::is_frame)
        }
        Parent::Page(_) => false,
    });
    if !can_scroll && !is_inside {
        return None;
    }
    let mut prop = None;
    section(ui, theme, "Scrolling", None, |ui| {
        let mut scroll = layers.common(|node| node.scroll);
        if can_scroll && dropdown(ui, theme, "Content", &mut scroll, &SCROLLS) {
            prop = scroll.map(Prop::Scroll);
        }
        let mut when = layers.common(|node| node.when_scrolled);
        if is_inside && dropdown(ui, theme, "This layer", &mut when, &WHEN_SCROLLED) {
            prop = when.map(Prop::WhenScrolled);
        }
    });
    let prop = prop?;
    Some(Edit {
        ops: layers.change(|_| vec![prop.clone()]),
        done: true,
    })
}

/// A dropdown for the variants of an enum. Choosing the current one again keeps its values.
fn kind<T: Clone>(ui: &mut Ui, theme: &Theme, name: &str, value: &mut T, kinds: &[(T, &str)]) {
    let current = mem::discriminant(value);
    let options: Vec<_> = kinds.iter().map(|(_, name)| *name).enumerate().collect();
    let mut index = kinds
        .iter()
        .position(|(kind, _)| mem::discriminant(kind) == current);
    if dropdown(ui, theme, name, &mut index, &options)
        && let Some((kind, _)) = index.and_then(|index| kinds.get(index))
    {
        *value = kind.clone();
    }
}

fn trigger(ui: &mut Ui, theme: &Theme, trigger: &mut Trigger) {
    let triggers = [
        (Trigger::Click, "On click"),
        (Trigger::Drag, "On drag"),
        (Trigger::Hover, "While hovering"),
        (Trigger::Press, "While pressing"),
        (Trigger::MouseEnter, "Mouse enter"),
        (Trigger::MouseLeave, "Mouse leave"),
        (Trigger::Key("Enter".to_owned()), "Key"),
        (Trigger::Delay(800.0), "After delay"),
    ];
    kind(ui, theme, "Trigger", trigger, &triggers);
    if let Trigger::Key(key) = trigger {
        let mut typed = key.clone();
        text_field(ui, theme, "Key, like Ctrl+K", &mut typed, None);
        // What is no key is forgotten, and the field shows the old one again.
        *key = shortcuts::normal(&typed).unwrap_or(mem::take(key));
    }
}

fn delay(ui: &mut Ui, theme: &Theme, layers: &Layers, index: usize) -> Option<Edit> {
    let number = Number {
        label: "Delay",
        range: 0.0..=60_000.0,
        unit: "ms",
    };
    number.show(
        ui,
        theme,
        layers,
        |node| match node.interactions.get(index).map(|i| &i.trigger) {
            Some(Trigger::Delay(time)) => *time,
            _ => 0.0,
        },
        |node, time| {
            let mut interactions = node.interactions.clone();
            if let Some(interaction) = interactions.get_mut(index) {
                interaction.trigger = Trigger::Delay(time);
            }
            vec![Prop::Interactions(interactions)]
        },
    )
}

fn action_rows(ui: &mut Ui, theme: &Theme, editor: &Editor, action: &mut Action, depth: usize) {
    let old = action.clone();
    // Another action keeps as much as it can use.
    let target = old.target().flatten();
    let transition = old.transition().copied().unwrap_or_default();
    let overlay = Overlay::default();
    let url = "https://".to_owned();
    let mut actions = vec![
        (Action::Navigate { target, transition }, "Navigate to"),
        (Action::Back, "Back"),
        (Action::ScrollTo { target, transition }, "Scroll to"),
        (Action::OpenLink { url }, "Open link"),
        (
            Action::OpenOverlay {
                target,
                overlay,
                transition,
            },
            "Open overlay",
        ),
        (Action::SwapOverlay { target, transition }, "Swap overlay"),
        (Action::CloseOverlay, "Close overlay"),
    ];
    let change = Action::ChangeTo { target, transition };
    let layer = editor.selection().first();
    let has_variants = layer.is_some_and(|layer| !editor.targets(*layer, &change).is_empty());
    if has_variants || matches!(old, Action::ChangeTo { .. }) {
        actions.push((change, "Change to"));
    }
    let collections = editor.document().collections();
    let variables = collections.iter().flat_map(|all| &all.variables);
    let variables = variables.map(|variable| (Some(variable.id), variable.name.as_str()));
    let variables: Vec<_> = variables.collect();
    let set = Action::SetVariable {
        variable: None,
        to: String::new(),
    };
    if !variables.is_empty() || matches!(old, Action::SetVariable { .. }) {
        actions.push((set, "Set variable"));
    }
    let modes = mode_names(collections);
    if !modes.is_empty() || matches!(old, Action::SetMode { .. }) {
        actions.push((Action::SetMode { mode: None }, "Set mode"));
    }
    if depth < MAX_CONDITIONS || matches!(old, Action::If { .. }) {
        // What happened always until now happens under a condition.
        let branch = Branch {
            condition: String::new(),
            actions: vec![old],
        };
        let condition = Action::If {
            branches: vec![branch],
            otherwise: vec![],
        };
        actions.push((condition, "If"));
    }
    kind(ui, theme, "Action", action, &actions);
    if let Action::OpenLink { url } = action {
        let error = web_link(url)
            .is_none()
            .then_some("Needs https:// or http://");
        text_field(ui, theme, "Address", url, error);
    }
    let Some(layer) = layer else {
        return;
    };
    match action {
        Action::SetVariable { variable, to } => {
            chosen(ui, theme, "Variable", variable, variables);
            if let Some(variable) = *variable {
                let modes = editor.document().modes_at(*layer);
                formula(
                    ui,
                    theme,
                    editor,
                    "New value, like count + 1",
                    to,
                    |typed| editor.document().new_value(variable, typed, &modes).err(),
                );
            }
        }
        Action::SetMode { mode } => {
            let modes = modes
                .iter()
                .map(|(mode, name)| (Some(*mode), name.as_str()));
            chosen(ui, theme, "Mode", mode, modes.collect());
        }
        _ => {}
    }
    let targets = editor.targets(*layer, action);
    let is_possible = editor.document().is_possible(editor.page(), action);
    if let Some(target) = action.target_mut() {
        let mut options = vec![(None, "Choose…")];
        options.extend(names(editor, &targets, Some));
        if target.is_some_and(|target| !targets.contains(&target)) {
            options.push((*target, "Not on this page"));
        }
        let mut chosen = Some(*target);
        if dropdown(ui, theme, "Target", &mut chosen, &options) {
            *target = chosen.flatten();
        }
        if target.is_some() && !is_possible {
            warn(ui, theme, "Its target is gone, so nothing happens.");
        }
    }
    if let Action::OpenOverlay { overlay, .. } = action {
        let mut place = Some(overlay.place);
        named_row(ui, "Place", |ui| {
            if dropdown(ui, theme, "Place", &mut place, &PLACES) {
                overlay.place = place.unwrap_or_default();
            }
        });
        for (label, value) in [
            ("Dim background", &mut overlay.dims),
            ("Close when clicking outside", &mut overlay.closes_outside),
        ] {
            let mut state = Some(*value);
            if checkbox(ui, theme, label, &mut state) {
                *value = state.unwrap_or(*value);
            }
        }
    }
}

/// Like "Colors: Dark". A collection with a single mode has nothing to choose.
fn mode_names(collections: &[Collection]) -> Vec<((CollectionId, ModeId), String)> {
    let choices = collections.iter().filter(|all| all.modes.len() > 1);
    let modes = choices.flat_map(|all| {
        let name = |mode: &Mode| format!("{}: {}", all.name, mode.name);
        all.modes
            .iter()
            .map(move |mode| ((all.id, mode.id), name(mode)))
    });
    modes.collect()
}

/// A dropdown for something that is not decided at first, and that can be deleted later.
fn chosen<T: Copy + PartialEq>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    value: &mut Option<T>,
    mut options: Vec<(Option<T>, &str)>,
) {
    options.insert(0, (None, "Choose…"));
    if !options.iter().any(|(option, _)| option == value) {
        options.push((*value, "Deleted"));
    }
    let mut now = Some(*value);
    if dropdown(ui, theme, name, &mut now, &options) {
        *value = now.flatten();
    }
}

fn formula(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    name: &str,
    stored: &mut String,
    check: impl Fn(&str) -> Option<ExpressionError>,
) {
    let old = editor.document().typed_formula(stored);
    let mut typed = old.clone();
    // An error says at which character of the shown text it is.
    let error = check(&typed).map(|error| error.to_string());
    text_field(ui, theme, name, &mut typed, error.as_deref());
    if typed != old {
        *stored = editor.document().stored_formula(&typed);
    }
}

/// `place` is the position of the interaction in its layer, and of the action in it.
fn transition_rows(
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
fn curve(text: &str) -> Option<[f64; 4]> {
    let numbers = text.split(',').map(|part| part.trim().parse::<f64>());
    let numbers: Vec<_> = numbers.collect::<Result<_, _>>().ok()?;
    let [x1, y1, x2, y2] = numbers.try_into().ok()?;
    let is_valid = [x1, x2].iter().all(|x| (0.0..=1.0).contains(x))
        && [y1, y2].iter().all(|y| (-10.0..=10.0).contains(y));
    is_valid.then_some([x1, y1, x2, y2])
}

/// The way over time: to the right is later, and up is further.
fn preview(ui: &mut Ui, theme: &Theme, easing: Easing) {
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
    painter.line(points.collect(), Stroke::new(2.0, theme.accent));
}

/// The options of a dropdown for these layers.
fn names<'a, T>(
    editor: &'a Editor,
    layers: &[NodeId],
    value: impl Fn(NodeId) -> T,
) -> Vec<(T, &'a str)> {
    let name = |id: &NodeId| Some((value(*id), editor.document().node(*id)?.name.as_str()));
    layers.iter().filter_map(name).collect()
}

fn warn(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(RichText::new(text).color(theme.status_danger));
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
