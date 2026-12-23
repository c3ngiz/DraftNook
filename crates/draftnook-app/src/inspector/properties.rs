//! Properties of components: filling them in, defining them, and linking layers to them.

use draftnook_doc::{
    Component, NodeKind, Property, PropertyId, PropertyKind, PropertyValue, web_link,
};
use draftnook_editor::{Editor, Layers, PropertyEdit};
use draftnook_ui::tokens::height;
use draftnook_ui::{
    ButtonKind, FieldResult, Icon, Theme, button, dropdown, icon_button, section, text_field,
    toggle,
};
use eframe::egui::{OpenUrl, Ui, vec2};

use super::named_row;
use super::picker::Picker;

/// One control for each property of the component that the selected instances show.
pub fn fill_in(ui: &mut Ui, picker: &mut Picker) -> Option<PropertyEdit> {
    let mut edit = None;
    for choice in picker.editor.property_choices() {
        let property = choice.property;
        let current = choice.current;
        let new = ui.push_id(property.id, |ui| {
            named_row(ui, &property.name, |ui| {
                value(ui, picker, &property, current)
            })
        });
        if let Some(value) = new.inner {
            edit = Some(PropertyEdit::SetValue(property.id, value));
        }
    }
    edit
}

/// Returns a new value. `current` is `None` if there are several.
fn value(
    ui: &mut Ui,
    picker: &mut Picker,
    property: &Property,
    current: Option<PropertyValue>,
) -> Option<PropertyValue> {
    let theme = picker.theme;
    match property.default.kind() {
        PropertyKind::Visible => {
            let mut state = match current {
                Some(PropertyValue::Visible(visible)) => Some(visible),
                _ => None,
            };
            // The row already shows the name.
            let changed = toggle(ui, theme, "", &mut state);
            state.filter(|_| changed).map(PropertyValue::Visible)
        }
        PropertyKind::Text => {
            let mut text = match current {
                Some(PropertyValue::Text(text)) => text,
                _ => "Mixed".to_owned(),
            };
            let result = text_field(ui, theme, &property.name, &mut text, None);
            (result == FieldResult::Committed).then_some(PropertyValue::Text(text))
        }
        PropertyKind::Component => {
            let current = match current {
                Some(PropertyValue::Component(component)) => Some(component),
                _ => None,
            };
            let options = picker.editor.property_options(property, current);
            let new = picker.pick(ui, &property.name, current, &options);
            new.map(PropertyValue::Component)
        }
    }
}

/// The properties of a selected component or set, with their default values.
pub fn define(ui: &mut Ui, picker: &mut Picker) -> Option<PropertyEdit> {
    let (theme, editor) = (picker.theme, picker.editor);
    let owner = editor.document().node(editor.selected_owner()?)?;
    let described = description(ui, theme, owner.as_component()?);
    let properties = owner.properties();
    if properties.is_empty() {
        return described;
    }
    let (_, edit) = section(ui, theme, "Properties", None, |ui| {
        let mut edit = None;
        for property in properties {
            let row = ui.push_id(property.id, |ui| {
                ui.horizontal(|ui| {
                    let free = ui.available_width() - height::CONTROL;
                    let size = vec2(free / 2.0 - ui.spacing().item_spacing.x, height::CONTROL);
                    let mut name = property.name.clone();
                    let field = |ui: &mut Ui| text_field(ui, theme, "Name", &mut name, None);
                    let field = ui.allocate_ui(size, field).inner;
                    let default = Some(property.default.clone());
                    let default = |ui: &mut Ui| {
                        ui.set_min_size(size);
                        value(ui, picker, property, default)
                    };
                    let new = ui.allocate_ui(size, default).inner;
                    let delete =
                        icon_button(ui, theme, Icon::Trash2, "Delete property", None, false);
                    match field {
                        FieldResult::Committed => Some(PropertyEdit::Rename(property.id, name)),
                        _ if delete.clicked() => Some(PropertyEdit::Delete(property.id)),
                        _ => new.map(|new| PropertyEdit::SetDefault(property.id, new)),
                    }
                })
                .inner
            });
            edit = edit.or(row.inner);
            if property.default.kind() == PropertyKind::Component {
                let chosen = ui.push_id((property.id, "preferred"), |ui| {
                    preferred(ui, picker, property)
                });
                edit = edit.or(chosen.inner);
            }
        }
        edit
    });
    edit.or(described)
}

fn description(ui: &mut Ui, theme: &Theme, component: &Component) -> Option<PropertyEdit> {
    let (_, edit) = section(ui, theme, "About", None, |ui| {
        let mut text = component.description.clone();
        let described = named_row(ui, "Description", |ui| {
            text_field(ui, theme, "Description", &mut text, None)
        });
        let mut link = component.link.clone();
        let is_wrong = !link.is_empty() && web_link(&link).is_none();
        let error = is_wrong.then_some("Needs https://");
        let linked = named_row(ui, "Link", |ui| {
            text_field(ui, theme, "Link", &mut link, error)
        });
        match (described, linked) {
            (FieldResult::Committed, _) => Some(PropertyEdit::Describe(text)),
            (_, FieldResult::Committed) => Some(PropertyEdit::SetLink(link)),
            _ => None,
        }
    });
    edit
}

/// What the author wrote about the component of an instance. The link opens on a click.
pub fn about(ui: &mut Ui, theme: &Theme, component: &Component) {
    if !component.description.is_empty() {
        ui.weak(&component.description);
    }
    if let Some(link) = web_link(&component.link) {
        let clicked = button(ui, theme, "Open documentation", ButtonKind::Secondary);
        if clicked.on_hover_text(link).clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(link));
        }
    }
}

/// Adds a component to those that are offered first, or removes it.
fn preferred(ui: &mut Ui, picker: &mut Picker, property: &Property) -> Option<PropertyEdit> {
    let options = picker.editor.property_options(property, None);
    let label = match property.preferred.len() {
        0 => "None".to_owned(),
        count => format!("{count} preferred"),
    };
    let chosen = named_row(ui, "Offered first", |ui| {
        picker.list(
            ui,
            "Offered first",
            &label,
            None,
            &property.preferred,
            &options,
        )
    });
    chosen.map(|id| PropertyEdit::TogglePreferred(property.id, id))
}

#[derive(Clone, Copy, PartialEq)]
enum Link {
    None,
    Property(PropertyId),
    New,
}

/// For layers inside of a component: which properties decide about them.
pub fn link(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<PropertyEdit> {
    let owner = editor.owner_around()?;
    let properties = editor.document().properties(owner);
    let mut kinds = vec![(PropertyKind::Visible, "Visibility")];
    if layers.all(|node| matches!(node.kind, NodeKind::Text(_))) {
        kinds.push((PropertyKind::Text, "Text"));
    }
    let mut ids = editor.selection().iter();
    if ids.all(|id| editor.document().instance(*id).is_some()) {
        kinds.push((PropertyKind::Component, "Component"));
    }
    let (_, edit) = section(ui, theme, "Use a property", None, |ui| {
        let mut edit = None;
        for (kind, name) in kinds {
            let fitting = properties
                .iter()
                .filter(|property| property.default.kind() == kind);
            let fitting = fitting.map(|property| (Link::Property(property.id), &*property.name));
            let mut options = vec![(Link::None, "None")];
            options.extend(fitting);
            options.push((Link::New, "New property"));
            let mut link = layers.common(|node| match node.links.get(&kind) {
                // A layer can come from another component.
                Some(id) if properties.iter().any(|property| property.id == *id) => {
                    Link::Property(*id)
                }
                _ => Link::None,
            });
            let changed = named_row(ui, name, |ui| {
                dropdown(ui, theme, name, &mut link, &options)
            });
            if changed {
                edit = link.map(|link| match link {
                    Link::None => PropertyEdit::Link(kind, None),
                    Link::Property(id) => PropertyEdit::Link(kind, Some(id)),
                    Link::New => PropertyEdit::Create(kind),
                });
            }
        }
        edit
    });
    edit
}
