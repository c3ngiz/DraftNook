//! Connects properties to variables.

use draftnook_doc::{BindTarget, CollectionId, ModeId, VariableId, VariableKind, VariableValue};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ButtonKind, Icon, Theme, ValueRow, button, chip, dropdown, field_button, pair, search_field,
    value_row,
};
use eframe::egui::{
    Align, Label, Layout, Popup, PopupCloseBehavior, RectAlign, Response, RichText, ScrollArea, Ui,
    vec2,
};

use super::paints::rgba;

const LIST_HEIGHT: f32 = 280.0;
const WIDTH: f32 = 224.0;

/// A field for a property that can follow a variable. Then it shows the name of that
/// variable instead of `field`. All targets get the same variable.
pub fn bindable(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    targets: &[BindTarget],
    label: &str,
    field: impl FnOnce(&mut Ui) -> Option<Edit>,
) -> Option<Edit> {
    let editor = layers.editor();
    let current = bound(layers, targets);
    let kind = targets.first()?.kind();
    let open = |button: &Response| popup(theme, editor, kind, current, None, button);
    if let Some(variable) = current.and_then(|id| editor.document().variable(id)) {
        let chip = chip(ui, theme, label, &variable.name, "Detach variable");
        if chip.removed {
            return Some(connect(layers, targets, None));
        }
        let chosen = open(&chip.response)?;
        return Some(connect(layers, targets, Some(chosen)));
    }
    let response = ui.scope(field);
    if !has_variables(layers, targets) {
        return response.inner;
    }
    let rect = response.response.rect;
    let name = format!("Use a variable for {label}");
    let button = field_button(ui, theme, rect, Icon::Variable, &name);
    let chosen = open(&button);
    let chosen = chosen.map(|id| connect(layers, targets, Some(id)));
    response.inner.or(chosen)
}

/// For properties without a field of their own.
pub fn only_variable(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    target: BindTarget,
    label: &str,
) -> Option<Edit> {
    let targets = &[target];
    let is_bound = bound(layers, targets).is_some();
    if !is_bound && !has_variables(layers, targets) {
        return None;
    }
    if is_bound {
        return bindable(ui, theme, layers, targets, label, |_| None);
    }
    let text = format!("{label} from a variable");
    let button = button(ui, theme, &text, ButtonKind::Secondary);
    let chosen = popup(theme, layers.editor(), target.kind(), None, None, &button)?;
    Some(connect(layers, targets, Some(chosen)))
}

/// One dropdown for each collection with several modes. `current` returns what was chosen
/// here: `Some(None)` stands for "Auto", and `None` for several different choices.
pub fn modes(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    current: impl Fn(CollectionId) -> Option<Option<ModeId>>,
) -> Option<(CollectionId, Option<ModeId>)> {
    let collections = editor.document().collections().iter();
    let mut chosen = None;
    for collection in collections.filter(|collection| collection.modes.len() > 1) {
        let modes = collection.modes.iter();
        let modes = modes.map(|mode| (Some(mode.id), mode.name.as_str()));
        let options: Vec<_> = [(None, "Auto")].into_iter().chain(modes).collect();
        let mut value = current(collection.id);
        let (_, changed) = pair(
            ui,
            |ui| {
                let size = vec2(ui.available_width(), height::CONTROL);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(&collection.name).truncate());
                });
            },
            |ui| {
                let field = |ui: &mut Ui| dropdown(ui, theme, "Mode", &mut value, &options);
                ui.push_id(collection.id, field).inner
            },
        );
        if let Some(value) = value.filter(|_| changed) {
            chosen = Some((collection.id, value));
        }
    }
    chosen
}

fn connect(layers: &Layers, targets: &[BindTarget], variable: Option<VariableId>) -> Edit {
    Edit {
        ops: layers.editor().bind(targets, variable),
        done: true,
    }
}

/// The variable that all of these properties follow, in all layers.
fn bound(layers: &Layers, targets: &[BindTarget]) -> Option<VariableId> {
    let common = |target| layers.common(|node| node.bindings.get(target).copied());
    let first = common(targets.first()?)??;
    let is_same = |target| common(target) == Some(Some(first));
    targets.iter().all(is_same).then_some(first)
}

fn has_variables(layers: &Layers, targets: &[BindTarget]) -> bool {
    // Styles have no connections of this kind.
    if layers.is_style() {
        return false;
    }
    let collections = layers.editor().document().collections().iter();
    let mut variables = collections.flat_map(|collection| &collection.variables);
    let kind = targets.first().map(|target| target.kind());
    variables.any(|variable| Some(variable.kind) == kind)
}

/// Opens the list below a button.
pub fn popup(
    theme: &Theme,
    editor: &Editor,
    kind: VariableKind,
    current: Option<VariableId>,
    edited: Option<VariableId>,
    button: &Response,
) -> Option<VariableId> {
    let popup = Popup::menu(button)
        .align(RectAlign::LEFT_START)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(space::L);
    let shown = popup.show(|ui| {
        let chosen = choose(ui, theme, editor, kind, current, edited);
        if chosen.is_some() {
            ui.close();
        }
        chosen
    });
    shown?.inner
}

/// Shows the variables of this kind and returns the one that was clicked. `edited` is a
/// variable that should use it, which leaves out everything that depends on it.
pub fn choose(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    kind: VariableKind,
    current: Option<VariableId>,
    edited: Option<VariableId>,
) -> Option<VariableId> {
    let document = editor.document();
    ui.set_width(WIDTH);
    let id = ui.scope_id().with("filter");
    let mut filter: String = ui.data(|data| data.get_temp(id).unwrap_or_default());
    search_field(ui, theme, "Search variables", &mut filter);
    let query = filter.trim().to_lowercase();
    ui.data_mut(|data| data.insert_temp(id, filter));
    let mut chosen = None;
    let mut is_empty = true;
    ScrollArea::vertical()
        .max_height(LIST_HEIGHT)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for collection in document.collections() {
                let variables = collection.variables.iter();
                let mut variables = variables
                    .filter(|variable| variable.kind == kind)
                    .filter(|variable| edited.is_none_or(|id| document.can_alias(id, variable.id)))
                    .filter(|variable| variable.name.to_lowercase().contains(&query))
                    .peekable();
                if variables.peek().is_none() {
                    continue;
                }
                is_empty = false;
                ui.weak(&collection.name);
                for variable in variables {
                    let value = editor.variable_value(variable.id);
                    let color = match value {
                        Some(VariableValue::Color(color)) => Some(rgba(*color)),
                        _ => None,
                    };
                    let row = ValueRow {
                        name: &variable.name,
                        color,
                        value: &value.map(text).unwrap_or_default(),
                        selected: current == Some(variable.id),
                    };
                    let row = ui.push_id(variable.id, |ui| value_row(ui, theme, &row));
                    if row.inner.clicked() {
                        chosen = Some(variable.id);
                    }
                }
            }
        });
    if is_empty {
        ui.label(RichText::new("No matching variables").color(theme.text_muted));
    }
    chosen
}

/// Short, for a list. Colors are shown as such.
fn text(value: &VariableValue) -> String {
    match value {
        VariableValue::Color(_) | VariableValue::Alias(_) => String::new(),
        VariableValue::Number(number) => number.to_string(),
        VariableValue::Text(text) => text.chars().take(16).collect(),
        VariableValue::Boolean(true) => "Yes".to_owned(),
        VariableValue::Boolean(false) => "No".to_owned(),
    }
}
