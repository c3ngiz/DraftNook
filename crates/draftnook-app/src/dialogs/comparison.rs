//! Old and new values beside each other.

use draftnook_doc::{
    Collection, Color, Document, Modes, Style, StyleValue, VariableId, VariableValue,
};
use draftnook_ui::tokens::{height, radius};
use eframe::egui::{Rect, Sense, Ui, vec2};

use crate::canvas::overlay::color32;
use crate::inspector::colors::rgba;

pub const TITLES: [&str; 2] = ["Now", "New"];

/// A value that is different now, with its name.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub values: [Shown; 2],
}

#[derive(Debug, Default, PartialEq)]
pub struct Shown {
    color: Option<Color>,
    text: String,
}

pub fn show_rows(ui: &mut Ui, rows: &[Row]) {
    for row in rows {
        ui.weak(&row.name);
        ui.columns_const(|columns: &mut [Ui; 2]| {
            for ((ui, title), shown) in columns.iter_mut().zip(TITLES).zip(&row.values) {
                shown.show(ui, title);
            }
        });
    }
}

impl Shown {
    fn show(&self, ui: &mut Ui, title: &str) {
        ui.horizontal(|ui| {
            ui.weak(title);
            if let Some(color) = self.color {
                let side = height::CONTROL / 2.0;
                let (rect, _): (Rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                ui.painter()
                    .rect_filled(rect, radius::CONTROL, color32(color));
            }
            ui.label(&self.text);
        });
    }
}

pub fn shown_style(document: &Document, style: &Style) -> Shown {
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
pub fn changed_values(states: [(&Document, &Collection); 2]) -> Vec<Row> {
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
    use draftnook_editor::Editor;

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
