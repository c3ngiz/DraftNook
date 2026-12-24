//! The prototype tab: where a prototype starts, and what happens in it.

use std::mem;

use draftnook_doc::{
    Action, Device, Flow, Interaction, Node, NodeId, Op, Page, PageProp, Parent, Prop, Scroll,
    Transition, Trigger, WhenScrolled,
};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_ui::{ButtonKind, Theme, button, dropdown, section, text_field};
use eframe::egui::{RichText, ScrollArea, Ui};

mod action;
mod actions;
mod transitions;

use super::{Number, named_row};
use crate::inspector::list::{change_lists, list};
use crate::shortcuts;

const DEVICES: [(Device, &str); 4] = [
    (Device::None, "No device"),
    (Device::Phone, "Phone"),
    (Device::Tablet, "Tablet"),
    (Device::Laptop, "Laptop"),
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
    Edit::finished(vec![Op::SetPage { page, prop }])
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
    let Some(result) = result else {
        return numbers;
    };
    let new = Interaction {
        trigger: Trigger::Click,
        actions: vec![Action::Navigate {
            target: None,
            transition: Transition::default(),
        }],
    };
    let is_same = shown.is_some();
    Some(change_lists(
        layers,
        result,
        is_same,
        |node| &node.interactions,
        new,
        Prop::Interactions,
    ))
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
    Some(Edit::finished(layers.change(|_| vec![prop.clone()])))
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
mod tests {}
