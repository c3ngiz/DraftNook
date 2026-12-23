//! The component that an instance shows, and what the instance changes about it.

use draftnook_doc::{NodeId, NodeKind, Override, Prop};
use draftnook_editor::{Command, Editor, PropertyEdit, VariantEdit};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{Icon, Theme, fonts, icon_button, search_dropdown, section};
use eframe::egui::{Align, Align2, Label, Layout, Rect, Ui, vec2};

use super::{properties, variants};

pub enum Request {
    /// Show this component instead.
    Swap(NodeId),
    Variant(VariantEdit),
    Property(PropertyEdit),
    Reset(Override),
    Run(Command),
}

/// Only for instances and the layers inside of them.
pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<Request> {
    let document = editor.document();
    let ids = editor.selection();
    if !ids.iter().all(|id| document.origin(*id).is_some()) {
        return None;
    }
    let is_instance = ids.iter().all(|id| document.instance(*id).is_some());
    let (_, request) = section(ui, theme, "Instance", None, |ui| {
        let chosen = is_instance
            .then(|| component(ui, theme, editor))
            .flatten()
            .map(Request::Swap);
        let variant = is_instance
            .then(|| variants::choose(ui, theme, editor))
            .flatten()
            .map(Request::Variant);
        let property = is_instance
            .then(|| properties::fill_in(ui, theme, editor))
            .flatten()
            .map(Request::Property);
        let command = commands(ui, theme, editor).map(Request::Run);
        let reset = match ids {
            [id] => changes(ui, theme, editor, *id).map(Request::Reset),
            _ => None,
        };
        chosen.or(variant).or(property).or(command).or(reset)
    });
    request
}

fn component(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<NodeId> {
    let current = editor.selected_component();
    let name = |id| editor.document().component_name(id).unwrap_or_default();
    let options = editor.swap_options();
    let names: Vec<_> = options.iter().map(|id| name(*id)).collect();
    let index = options.iter().position(|id| Some(*id) == current);
    let label = current.map_or("Mixed", name);
    let draw = |ui: &mut Ui, area: Rect, index: usize| {
        ui.painter().with_clip_rect(area).text(
            area.left_center(),
            Align2::LEFT_CENTER,
            names[index],
            fonts::regular(fonts::size::BODY),
            theme.text_primary,
        );
    };
    let new = search_dropdown(ui, theme, "Component", label, &names, index, draw)?;
    Some(options[new]).filter(|new| Some(*new) != current)
}

fn commands(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<Command> {
    let is_removed = editor.is_enabled(Command::RestoreComponent);
    let first = match is_removed {
        true => (Command::RestoreComponent, Icon::ArchiveRestore),
        false => (Command::GoToComponent, Icon::Component),
    };
    let buttons = [
        first,
        (Command::ResetInstance, Icon::RotateCcw),
        (Command::DetachInstance, Icon::Unlink),
    ];
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        for (command, icon) in buttons {
            let info = command.info();
            let shortcut = Some(info.shortcut()).filter(|text| !text.is_empty());
            let button = |ui: &mut Ui| icon_button(ui, theme, icon, info.name, shortcut, false);
            let response = ui.add_enabled_ui(editor.is_enabled(command), button);
            if response.inner.clicked() {
                clicked = Some(command);
            }
        }
        if is_removed {
            ui.weak("Component deleted");
        }
    });
    clicked
}

/// One row for each change, with a button that takes it back.
fn changes(ui: &mut Ui, theme: &Theme, editor: &Editor, id: NodeId) -> Option<Override> {
    let changes = editor.changes(id);
    if changes.is_empty() {
        return None;
    }
    ui.weak("Changed");
    let mut reset = None;
    for (index, change) in changes.into_iter().enumerate() {
        let layer = editor.changed_layer(id, change);
        // Such a change has no effect, but it can be removed.
        let layer = layer.map_or("Deleted layer", |node| node.name.as_str());
        let what = match &change.prop {
            Prop::Value(id, _) => editor.property_name(*id).unwrap_or("deleted property"),
            prop => name(prop),
        };
        let label = format!("{layer}: {what}");
        let size = vec2(ui.available_width(), height::CONTROL);
        let layout = Layout::right_to_left(Align::Center);
        let row = |ui: &mut Ui| {
            let button = ui.push_id(index, |ui| {
                icon_button(ui, theme, Icon::RotateCcw, "Reset", None, false)
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(label).truncate());
            });
            button.inner.clicked()
        };
        if ui.allocate_ui_with_layout(size, layout, row).inner {
            reset = Some(change.clone());
        }
    }
    reset
}

fn name(prop: &Prop) -> &'static str {
    match prop {
        Prop::Name(_) => "name",
        Prop::Transform(_) => "position",
        Prop::Size(_) => "size",
        Prop::Fills(_) => "fill",
        Prop::Strokes(_) => "stroke",
        Prop::Effects(_) => "effects",
        Prop::Exports(_) => "export",
        Prop::Layout(_) => "auto layout",
        Prop::Sizing(_) => "resizing",
        Prop::Limits(_) => "size limits",
        Prop::Absolute(_) => "place in the layout",
        Prop::CornerRadii(_) => "corners",
        Prop::Kind(NodeKind::Text(_)) => "typography",
        Prop::Kind(NodeKind::Frame { .. }) => "clip content",
        Prop::Kind(_) => "shape",
        Prop::Text(_) => "text",
        Prop::Swap(_) | Prop::Component(_) | Prop::ComponentSet(_) => "component",
        Prop::Opacity(_) => "opacity",
        Prop::Visible(_) => "visibility",
        Prop::Locked(_) => "lock",
        Prop::Binding(..) => "variable",
        Prop::Mode(..) => "mode",
        Prop::Style(..) => "style",
        Prop::Link(..) | Prop::Value(..) => "property",
    }
}
