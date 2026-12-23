//! A list of variables to choose from.

use draftnook_doc::{VariableId, VariableKind, VariableValue};
use draftnook_editor::Editor;
use draftnook_ui::{Theme, ValueRow, search_field, value_row};
use eframe::egui::{RichText, ScrollArea, Ui};

use super::paints::rgba;

const LIST_HEIGHT: f32 = 280.0;
const WIDTH: f32 = 224.0;

/// Shows the variables of this kind and returns the one that was clicked.
pub fn choose(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    kind: VariableKind,
    current: Option<VariableId>,
) -> Option<VariableId> {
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
            for collection in editor.document().collections() {
                let variables = collection.variables.iter();
                let mut variables = variables
                    .filter(|variable| variable.kind == kind)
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
