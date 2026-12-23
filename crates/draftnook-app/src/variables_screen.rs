//! The table of all variables (S-3), with one column for each mode.

use draftnook_doc::{
    Collection, CollectionId, Color, MAX_LENGTH, ModeId, Variable, VariableId, VariableKind,
    VariableValue,
};
use draftnook_editor::{Deletion, Edit, Editor, group_of};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ButtonKind, FieldResult, Icon, MenuItem, Rgba, Theme, button, checkbox, chip, field_button,
    fonts, icon, icon_button, menu_button, number_field, search_field, tabs, text_field,
};
use eframe::egui::{Align, Layout, RichText, ScrollArea, Ui, vec2};

use crate::inspector::paints::{self, Change, Look};
use crate::inspector::variables::popup;

const NAME_WIDTH: f32 = 260.0;
const VALUE_WIDTH: f32 = 220.0;
const SEARCH_WIDTH: f32 = 240.0;

const KINDS: [(VariableKind, Icon, &str); 4] = [
    (VariableKind::Color, Icon::Palette, "Color"),
    (VariableKind::Number, Icon::Hash, "Number"),
    (VariableKind::Text, Icon::Type, "Text"),
    (VariableKind::Boolean, Icon::ToggleLeft, "Yes or no"),
];

/// What only the screen knows.
#[derive(Default)]
pub struct VariablesScreen {
    collection: Option<CollectionId>,
    filter: String,
    /// The variable whose new name was refused.
    refused: Option<(VariableId, String)>,
    /// What the user wants to delete. The app asks first if it is used.
    pub deletion: Option<Deletion>,
}

/// Those of a library can only be changed there.
fn own_collections(editor: &Editor) -> impl Iterator<Item = &Collection> {
    let all = editor.document().collections().iter();
    all.filter(|collection| !collection.id.is_shared())
}

impl VariablesScreen {
    /// Returns false when it should close.
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor) -> bool {
        let mut stay = true;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Variables").font(fonts::semibold(fonts::size::TITLE)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                stay = !icon_button(ui, theme, Icon::X, "Close", Some("Esc"), false).clicked();
            });
        });
        let chosen = own_collections(editor).find(|all| Some(all.id) == self.collection);
        let chosen = chosen.or(own_collections(editor).next()).cloned();
        let Some(collection) = chosen else {
            ui.add_space(space::L);
            ui.label("No variables yet");
            let hint = "Variables give colors, numbers and texts a name that many layers can use.";
            ui.label(RichText::new(hint).color(theme.text_muted));
            if button(ui, theme, "Create collection", ButtonKind::Primary).clicked() {
                self.collection = Some(editor.add_collection());
            }
            return stay;
        };
        self.header(ui, theme, editor, &collection);
        let area = ScrollArea::both().auto_shrink(false);
        let edit = area.show(ui, |ui| self.table(ui, theme, editor, &collection));
        editor.edit(edit.inner);
        stay
    }

    fn header(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor, shown: &Collection) {
        ui.horizontal(|ui| {
            let names: Vec<_> = own_collections(editor)
                .map(|all| (all.id, all.name.clone()))
                .collect();
            let names: Vec<_> = names
                .iter()
                .map(|(id, name)| (*id, name.as_str()))
                .collect();
            let mut chosen = shown.id;
            tabs(ui, theme, &mut chosen, &names);
            self.collection = Some(chosen);
            if icon_button(ui, theme, Icon::Plus, "Add collection", None, false).clicked() {
                self.collection = Some(editor.add_collection());
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            let field = vec2(SEARCH_WIDTH, height::CONTROL);
            ui.allocate_ui(field, |ui| {
                let mut name = shown.name.clone();
                let result = ui.push_id(shown.id, |ui| {
                    text_field(ui, theme, "Name of the collection", &mut name, None)
                });
                if result.inner == FieldResult::Committed {
                    editor.rename_collection(shown.id, &name);
                }
            });
            ui.allocate_ui(field, |ui| {
                search_field(ui, theme, "Search variables", &mut self.filter);
            });
            let items = KINDS.map(|(kind, _, label)| MenuItem {
                action: kind,
                label,
                shortcut: "",
                enabled: true,
            });
            if let Some(kind) = menu_button(ui, theme, "Add variable", "Add variable", &items) {
                // Otherwise, nobody would see the new one.
                self.filter.clear();
                editor.add_variable(shown.id, kind);
            }
            let name = "Delete collection";
            if icon_button(ui, theme, Icon::Trash2, name, None, false).clicked() {
                self.deletion = Some(Deletion::Collection(shown.id));
            }
        });
        ui.add_space(space::S);
    }

    fn table(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &mut Editor,
        collection: &Collection,
    ) -> Option<Edit> {
        // Room for the ring of a focused field.
        ui.add_space(space::XS);
        self.modes(ui, theme, editor, collection);
        let query = self.filter.trim().to_lowercase();
        let variables = collection.variables.iter();
        let found = variables.filter(|variable| variable.name.to_lowercase().contains(&query));
        let found: Vec<_> = found.collect();
        if found.is_empty() {
            let text = match collection.variables.is_empty() {
                true => "This collection is empty. Add a variable to start.",
                false => "Nothing found",
            };
            ui.label(RichText::new(text).color(theme.text_muted));
        }
        let colors: Vec<Rgba> = {
            let colors = editor.document().colors(editor.page());
            colors.into_iter().map(paints::rgba).collect()
        };
        let mut edit = None;
        let mut renamed = None;
        let mut grips = vec![];
        let mut group = "";
        for (index, variable) in found.iter().enumerate() {
            let own_group = group_of(&variable.name);
            if own_group != group {
                group = own_group;
                ui.add_space(space::S);
                if !group.is_empty() {
                    ui.weak(group);
                }
            }
            let top = ui.cursor().top();
            let look = Look {
                theme,
                editor,
                colors: &colors,
                stop: None,
                saved: None,
                request: None,
                edited: Some(variable.id),
            };
            ui.push_id(variable.id, |ui| {
                ui.horizontal(|ui| {
                    let name = vec2(NAME_WIDTH, height::CONTROL);
                    ui.allocate_ui(name, |ui| {
                        ui.set_width(NAME_WIDTH);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = space::XS;
                            // `reorder` counts from the bottom, like a list of fills.
                            // With a filter, nobody could see where a row goes.
                            if query.is_empty() {
                                let grip = paints::grip(ui, theme);
                                grips.push((found.len() - 1 - index, grip, top));
                            }
                            let new = self.name(ui, theme, variable);
                            renamed = renamed.take().or(new);
                        });
                    });
                    for mode in &collection.modes {
                        ui.push_id(mode.id, |ui| {
                            ui.allocate_ui(vec2(VALUE_WIDTH, height::CONTROL), |ui| {
                                ui.set_width(VALUE_WIDTH);
                                edit = edit.take().or(cell(ui, &look, variable, mode.id));
                            })
                        });
                    }
                    let name = format!("Delete {}", variable.name);
                    if icon_button(ui, theme, Icon::Trash2, &name, None, false).clicked() {
                        self.deletion = Some(Deletion::Variable(variable.id));
                    }
                });
            });
        }
        let bottom = ui.min_rect().bottom();
        let moved = paints::reorder::<()>(ui, theme, &grips, bottom);
        if let Some(Change::Move { from, to }) = moved {
            let last = found.len() - 1;
            editor.move_variable(found[last - from].id, last - to);
        }
        if let Some((id, name)) = renamed {
            let is_free = editor.rename_variable(id, &name);
            self.refused = (!is_free).then_some((id, name));
        }
        edit
    }

    /// The names of the columns.
    fn modes(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor, collection: &Collection) {
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(NAME_WIDTH, height::CONTROL), |ui| {
                ui.set_width(NAME_WIDTH);
                ui.weak("Name");
            });
            for mode in &collection.modes {
                let field = |ui: &mut Ui| {
                    let mut name = mode.name.clone();
                    let result = text_field(ui, theme, "Name of the mode", &mut name, None);
                    (result == FieldResult::Committed).then_some(name)
                };
                let is_last = collection.modes.len() == 1;
                let field = |ui: &mut Ui| {
                    let row = ui.push_id(mode.id, |ui| {
                        let name = field(ui);
                        let area = ui.min_rect();
                        let text = format!("Delete {}", mode.name);
                        let delete = !is_last
                            && field_button(ui, theme, area, Icon::Trash2, &text).clicked();
                        (name, delete)
                    });
                    row.inner
                };
                let row = ui.allocate_ui(vec2(VALUE_WIDTH, height::CONTROL), field);
                let (name, delete) = row.inner;
                if let Some(name) = name {
                    editor.rename_mode(collection.id, mode.id, &name);
                }
                if delete {
                    self.deletion = Some(Deletion::Mode(collection.id, mode.id));
                }
            }
            if icon_button(ui, theme, Icon::Plus, "Add mode", None, false).clicked() {
                editor.add_mode(collection.id);
            }
        });
    }

    fn name(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        variable: &Variable,
    ) -> Option<(VariableId, String)> {
        let symbol = KINDS.iter().find(|(kind, ..)| *kind == variable.kind);
        if let Some((_, symbol, name)) = symbol {
            let symbol = icon(*symbol, fonts::size::BODY).color(theme.text_muted);
            ui.label(symbol).on_hover_text(*name);
        }
        let refused = self.refused.as_ref().filter(|(id, _)| *id == variable.id);
        let error = refused.map(|(_, name)| match name.trim().is_empty() {
            true => "A variable needs a name".to_owned(),
            false => format!("“{}” is taken", name.trim()),
        });
        let mut name = variable.name.clone();
        let result = text_field(ui, theme, "Name", &mut name, error.as_deref());
        (result == FieldResult::Committed).then_some((variable.id, name))
    }
}

/// The value of a variable in one mode. Another variable is shown with its name.
fn cell(ui: &mut Ui, look: &Look, variable: &Variable, mode: ModeId) -> Option<Edit> {
    let (theme, editor) = (look.theme, look.editor);
    let shown = editor.shown().variable(variable.id)?;
    let value = shown.values.get(&mode)?;
    let alias = match value {
        VariableValue::Alias(target) => Some(*target),
        _ => None,
    };
    // In a collection with other modes, the target shows its first one.
    let modes = [(look.editor.collection_of(variable.id)?.id, mode)].into();
    let real = editor.shown().variable_value(variable.id, &modes)?;
    let set = |value, done| {
        let ops = editor.set_value(variable.id, mode, value);
        Edit { ops, done }
    };
    if let VariableValue::Color(color) = real {
        let color = Color {
            variable: alias,
            ..*color
        };
        let (color, done) = paints::color(ui, look, color, ui.available_width())?;
        let value = match color.variable {
            Some(target) => VariableValue::Alias(target),
            None => VariableValue::Color(color),
        };
        return Some(set(value, done));
    }
    let current = alias.and_then(|id| editor.document().variable(id));
    let choose = |button: &_| {
        popup(
            theme,
            editor,
            variable.kind,
            alias,
            Some(variable.id),
            button,
        )
    };
    if let Some(target) = current {
        let chip = chip(ui, theme, "", &target.name, "Detach variable");
        if chip.removed {
            return Some(set(real.clone(), true));
        }
        return Some(set(VariableValue::Alias(choose(&chip.response)?), true));
    }
    let field = ui.scope(|ui| match real {
        VariableValue::Number(number) => {
            let edit = number_field(ui, theme, "Value", Some(*number), "")?;
            let saved = match variable.values.get(&mode) {
                Some(VariableValue::Number(saved)) => *saved,
                _ => *number,
            };
            let number = edit.change.apply(saved, &(-MAX_LENGTH..=MAX_LENGTH));
            Some(set(VariableValue::Number(number), edit.done))
        }
        VariableValue::Text(text) => {
            let mut text = text.clone();
            let result = text_field(ui, theme, "Empty text", &mut text, None);
            let is_new = result == FieldResult::Committed;
            is_new.then(|| set(VariableValue::Text(text), true))
        }
        VariableValue::Boolean(is_on) => {
            let mut is_on = Some(*is_on);
            let is_new = checkbox(ui, theme, "Yes", &mut is_on);
            let is_on = is_on.filter(|_| is_new)?;
            Some(set(VariableValue::Boolean(is_on), true))
        }
        VariableValue::Color(_) | VariableValue::Alias(_) => None,
    });
    let mut rect = field.response.rect;
    rect.set_width(VALUE_WIDTH);
    let name = "Use another variable";
    let button = field_button(ui, theme, rect, Icon::Variable, name);
    let chosen = choose(&button).map(|id| set(VariableValue::Alias(id), true));
    field.inner.or(chosen)
}
