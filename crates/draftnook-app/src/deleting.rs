//! Asks before something is deleted that layers use, and shows where.

use draftnook_editor::{Deletion, Editor, Uses};
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, dialog_with};
use eframe::egui::{Context, ScrollArea, Ui};

const LIST_HEIGHT: f32 = 240.0;

pub struct Deleting {
    deletion: Deletion,
    name: String,
    uses: Uses,
}

/// What happened after the question.
#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    Delete,
    ShowLayers,
    Cancel,
}

impl Deleting {
    /// Without any use, nothing can go wrong, so it is deleted at once.
    pub fn start(editor: &mut Editor, deletion: Deletion) -> Option<Self> {
        let uses = editor.uses(deletion);
        if uses.is_empty() {
            editor.delete_all(&[deletion]);
            return None;
        }
        Some(Self {
            deletion,
            name: editor.name_of(deletion),
            uses,
        })
    }

    pub fn ask(&self, ctx: &Context, theme: &Theme, editor: &mut Editor) -> Option<Answer> {
        let mut choices = vec![(Answer::Delete, "Delete", ButtonKind::Danger)];
        if !self.uses.layers.is_empty() {
            choices.push((Answer::ShowLayers, "Select layers", ButtonKind::Secondary));
        }
        choices.push((Answer::Cancel, "Cancel", ButtonKind::Secondary));
        let title = format!("Delete “{}”?", self.name);
        let text = match self.deletion {
            Deletion::Mode(..) => "It is chosen here. These places then use “Auto”.",
            _ => {
                "It is used here. Everything keeps its current values, but no longer changes together."
            }
        };
        let names: Vec<_> = {
            let layers = self.uses.layers.iter();
            let layers = layers.filter_map(|(_, id)| editor.document().node(*id));
            let layers = layers.map(|node| node.name.as_str());
            let others = self.uses.others.iter().map(String::as_str);
            others.chain(layers).collect()
        };
        let content = |ui: &mut Ui| {
            let area = ScrollArea::vertical().max_height(LIST_HEIGHT);
            let height = ui.text_style_height(&eframe::egui::TextStyle::Body);
            area.show_rows(ui, height, names.len(), |ui, rows| {
                ui.set_width(ui.available_width());
                for name in &names[rows] {
                    ui.weak(*name);
                }
            });
            ui.add_space(space::L);
        };
        let answer = dialog_with(ctx, theme, &title, text, &choices, content);
        match answer {
            Some(Answer::Delete) => editor.delete_all(&[self.deletion]),
            Some(Answer::ShowLayers) => editor.select_uses(&self.uses),
            _ => {}
        }
        answer
    }
}
