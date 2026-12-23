//! Compares the copies in this file with a new version of their library (S-16).

use draftnook_doc::{
    Collection, Color, Document, ItemContent, ItemId, ItemKind, Modes, NodeId, Style, StyleValue,
    VariableId, VariableValue,
};
use draftnook_editor::{Editor, LoadedLibrary, Update};
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{ButtonKind, Theme, checkbox, dialog, dialog_with};
use eframe::egui::{Context, Rect, RichText, ScrollArea, Sense, TextureHandle, Ui, vec2};

use crate::inspector::rgba;
use crate::previews::{self, WHOLE};
use crate::publish_dialog::kind_name;

const LIST_HEIGHT: f32 = 380.0;
/// The side of a picture, in points.
const PICTURE: f32 = 140.0;

pub struct UpdatesDialog {
    entries: Vec<Entry>,
}

struct Entry {
    update: Update,
    /// `None` if there is nothing to accept.
    accepted: Option<bool>,
    comparison: Comparison,
}

/// The old and the new state.
enum Comparison {
    Pictures([Option<TextureHandle>; 2]),
    Values(Vec<Row>),
}

/// A value that is different now, with its name.
#[derive(Debug, PartialEq)]
struct Row {
    name: String,
    values: [Shown; 2],
}

#[derive(Debug, Default, PartialEq)]
struct Shown {
    color: Option<Color>,
    text: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Accept,
    Decline,
    Later,
}

impl UpdatesDialog {
    pub fn new(ctx: &Context, editor: &Editor) -> Self {
        let entries = editor.updates().into_iter().map(|update| Entry {
            accepted: update.new_name.is_some().then_some(true),
            comparison: compare(ctx, editor, &update),
            update,
        });
        Self {
            entries: entries.collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns an error to show, or an empty answer once the dialog is done.
    pub fn show(
        &mut self,
        ctx: &Context,
        theme: &Theme,
        editor: &mut Editor,
    ) -> Option<Result<(), String>> {
        let title = "Library updates";
        if self.is_empty() {
            let choices = [((), "Close", ButtonKind::Secondary)];
            let text = "Everything is up to date.";
            return dialog(ctx, theme, title, text, &choices).map(Ok);
        }
        let can_accept = self.entries.iter().any(|entry| entry.accepted.is_some());
        let choices = match can_accept {
            true => vec![
                (Answer::Accept, "Update", ButtonKind::Primary),
                (
                    Answer::Decline,
                    "Keep all as they are",
                    ButtonKind::Secondary,
                ),
                (Answer::Later, "Later", ButtonKind::Secondary),
            ],
            false => vec![(Answer::Decline, "Close", ButtonKind::Secondary)],
        };
        let text = "A library was published again. Choose what this file takes over. Your own \
                    changes of instances stay.";
        let answer = dialog_with(ctx, theme, title, text, &choices, |ui| {
            let area = ScrollArea::vertical().max_height(LIST_HEIGHT);
            area.show(ui, |ui| {
                ui.set_width(ui.available_width());
                for entry in &mut self.entries {
                    ui.push_id(entry.update.id, |ui| entry.show(ui, theme));
                    ui.add_space(space::M);
                }
            });
            ui.add_space(space::L);
        })?;
        let accepted: Vec<ItemId> = match answer {
            Answer::Later => return Some(Ok(())),
            Answer::Decline => vec![],
            Answer::Accept => {
                let accepted = self.entries.iter();
                let accepted = accepted.filter(|entry| entry.accepted == Some(true));
                accepted.map(|entry| entry.update.id).collect()
            }
        };
        let result = editor.accept_updates(&accepted);
        Some(result.map_err(|error| format!("The update does not fit into this file: {error}.")))
    }
}

impl Entry {
    fn show(&mut self, ui: &mut Ui, theme: &Theme) {
        let Update {
            name,
            new_name,
            kind,
            ..
        } = &self.update;
        let kind = kind_name(*kind);
        let Some(new_name) = new_name else {
            ui.label(format!("{name} ({kind})"));
            let text = "Removed from the library. This file keeps its copy.";
            ui.label(RichText::new(text).color(theme.text_muted));
            return;
        };
        let label = match new_name == name {
            true => format!("{name} ({kind})"),
            false => format!("{name} → {new_name} ({kind})"),
        };
        checkbox(ui, theme, &label, &mut self.accepted);
        let titles = ["Now", "New"];
        match &self.comparison {
            Comparison::Pictures(pictures) => {
                ui.columns_const(|columns: &mut [Ui; 2]| {
                    for ((ui, title), picture) in columns.iter_mut().zip(titles).zip(pictures) {
                        ui.label(RichText::new(title).color(theme.text_muted));
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(PICTURE, PICTURE), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(rect, radius::CONTROL, theme.canvas_background);
                        if let Some(picture) = picture {
                            let color = eframe::egui::Color32::WHITE;
                            painter.image(picture.id(), rect, WHOLE, color);
                        }
                    }
                });
            }
            Comparison::Values(rows) => {
                for row in rows {
                    ui.label(RichText::new(&row.name).color(theme.text_muted));
                    ui.columns_const(|columns: &mut [Ui; 2]| {
                        for ((ui, title), shown) in columns.iter_mut().zip(titles).zip(&row.values)
                        {
                            shown.show(ui, theme, title);
                        }
                    });
                }
            }
        }
    }
}

impl Shown {
    fn show(&self, ui: &mut Ui, theme: &Theme, title: &str) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).color(theme.text_muted));
            if let Some(color) = self.color {
                let side = height::CONTROL / 2.0;
                let (rect, _): (Rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                ui.painter()
                    .rect_filled(rect, radius::CONTROL, crate::overlay::color32(color));
            }
            ui.label(&self.text);
        });
    }
}

fn compare(ctx: &Context, editor: &Editor, update: &Update) -> Comparison {
    let mut libraries = editor.libraries().iter();
    let library = libraries.find(|loaded| loaded.library().id == update.library);
    let documents = [
        Some(editor.document()),
        library.map(LoadedLibrary::document),
    ];
    let contents = documents.map(|document| Some((document?, document?.item(update.id)?)));
    let draw = |document: &Document, id: NodeId| {
        let scene = draftnook_scene::build_layers(document, &[id], editor.fonts());
        let picture = previews::square(&scene, PICTURE, ctx.pixels_per_point())?;
        Some(ctx.load_texture("update", picture, Default::default()))
    };
    if update.kind == ItemKind::Component {
        return Comparison::Pictures(contents.map(|content| match content {
            Some((document, ItemContent::Component(subtree))) => draw(document, subtree.root),
            _ => None,
        }));
    }
    match contents {
        [
            Some((old, ItemContent::Collection(old_all))),
            Some((new, ItemContent::Collection(new_all))),
        ] => Comparison::Values(changed_values([(old, &old_all), (new, &new_all)])),
        [
            Some((old, ItemContent::Style(old_style))),
            Some((new, ItemContent::Style(new_style))),
        ] => Comparison::Values(vec![Row {
            name: String::new(),
            values: [shown_style(old, &old_style), shown_style(new, &new_style)],
        }]),
        _ => Comparison::Values(vec![]),
    }
}

fn shown_style(document: &Document, style: &Style) -> Shown {
    let count = |count: usize, what: &str| match count {
        1 => format!("1 {what}"),
        count => format!("{count} {what}s"),
    };
    match &style.value {
        StyleValue::Fills(_) => {
            let sample = document.sample_of(style.id);
            let color = sample.and_then(|node| node.colors().first().copied());
            Shown {
                color,
                text: color.map(hex).unwrap_or_default(),
            }
        }
        StyleValue::Text(style) => Shown {
            color: None,
            text: format!("{} {} {}", style.family, style.weight, style.size),
        },
        StyleValue::Effects(all) => Shown {
            color: None,
            text: count(all.len(), "effect"),
        },
        StyleValue::Guides(all) => Shown {
            color: None,
            text: count(all.len(), "layout guide"),
        },
    }
}

/// One row for each variable and mode that has another value or name now.
fn changed_values(states: [(&Document, &Collection); 2]) -> Vec<Row> {
    let [(_, old), (_, new)] = states;
    let mut ids: Vec<VariableId> = new.variables.iter().map(|variable| variable.id).collect();
    let removed = old.variables.iter().map(|variable| variable.id);
    ids.extend(removed.filter(|id| new.variables.iter().all(|new| new.id != *id)));
    let mut rows = vec![];
    for id in ids {
        let names = states.map(|(document, _)| {
            let variable = document.variable(id);
            variable.map(|variable| variable.name.clone())
        });
        let modes = new.modes.iter().chain(&old.modes);
        let mut seen = vec![];
        for mode in modes {
            if seen.contains(&mode.id) {
                continue;
            }
            seen.push(mode.id);
            let values = states.map(|(document, all)| {
                let has_mode = all.modes.iter().any(|other| other.id == mode.id);
                let modes = Modes::from([(all.id, mode.id)]);
                let value = document.variable_value(id, &modes).filter(|_| has_mode);
                value.map_or(Shown::default(), shown_value)
            });
            if values[0] == values[1] && names[0] == names[1] {
                continue;
            }
            let name = match &names {
                [Some(old), Some(new)] if old != new => format!("{old} → {new}"),
                [Some(name), None] => format!("{name} (removed)"),
                [None, Some(name)] => format!("{name} (added)"),
                [name, _] => name.clone().unwrap_or_default(),
            };
            let name = match new.modes.len().max(old.modes.len()) {
                1 => name,
                _ => format!("{name}, {}", mode.name),
            };
            rows.push(Row { name, values });
        }
    }
    rows
}

fn shown_value(value: &VariableValue) -> Shown {
    let text = match value {
        VariableValue::Color(color) => {
            return Shown {
                color: Some(color.plain()),
                text: hex(*color),
            };
        }
        VariableValue::Number(number) => number.to_string(),
        VariableValue::Text(text) => text.clone(),
        VariableValue::Boolean(true) => "Yes".to_owned(),
        VariableValue::Boolean(false) => "No".to_owned(),
        // Values are looked up, so there are none here.
        VariableValue::Alias(_) => String::new(),
    };
    Shown { color: None, text }
}

fn hex(color: Color) -> String {
    draftnook_ui::to_hex(rgba(color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::Op;

    #[test]
    fn only_changed_values_are_listed() {
        let mut editor = Editor::new(Document::new());
        let id = editor.add_collection();
        for _ in 0..3 {
            editor.add_variable(id, draftnook_doc::VariableKind::Number);
        }
        editor.add_mode(id);
        let old = editor.document().clone();
        let mut all = old.collections().to_vec();
        let dark = all[0].modes[1].id;
        let [first, second, _] = &mut all[0].variables[..] else {
            panic!("there are three variables");
        };
        first.values.insert(dark, VariableValue::Number(5.0));
        second.name = "gap".to_owned();
        all[0].variables.pop();
        let mut new = old.clone();
        new.apply(Op::SetCollections(all)).unwrap();
        let states = [&old, &new].map(|document| (document, &document.collections()[0]));
        let rows = changed_values(states);
        let names: Vec<_> = rows.iter().map(|row| row.name.as_str()).collect();
        let expected = [
            "number 1, Mode 2",
            "number 2 → gap, Mode 1",
            "number 2 → gap, Mode 2",
            "number 3 (removed), Mode 1",
            "number 3 (removed), Mode 2",
        ];
        assert_eq!(names, expected);
        assert_eq!(
            rows[0].values.each_ref().map(|shown| shown.text.as_str()),
            ["0", "5"]
        );
    }
}
