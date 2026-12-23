//! Chooses the libraries that a file can use.

use draftnook_doc::Library;
use draftnook_editor::Editor;
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, checkbox, dialog_with};
use eframe::egui::{Context, RichText, ScrollArea};

const LIST_HEIGHT: f32 = 280.0;

pub struct LibrariesDialog {
    /// Published in the folder, without their documents.
    available: Vec<Library>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    FindUpdates,
    Close,
}

impl LibrariesDialog {
    pub fn new(available: Vec<Library>, editor: &Editor) -> Self {
        // A file does not need itself.
        let own = editor.source().published_id();
        let others = available.into_iter().filter(|all| Some(all.id) != own);
        Self {
            available: others.collect(),
        }
    }

    pub fn show(&self, ctx: &Context, theme: &Theme, editor: &mut Editor) -> Option<Answer> {
        let enabled = editor.source().libraries().enabled.clone();
        let is_missing = |id| self.available.iter().all(|all| all.id != id);
        let missing = enabled.iter().filter(|all| is_missing(all.id));
        let missing: Vec<_> = missing.collect();
        let text = match self.available.is_empty() && missing.is_empty() {
            true => {
                "No other file has published a library yet. Open the file with your components \
                 and choose “Publish as library…”."
            }
            false => "Their components, styles and variables can be used in this file.",
        };
        let mut choices = vec![(Answer::Close, "Close", ButtonKind::Secondary)];
        if !enabled.is_empty() {
            let secondary = ButtonKind::Secondary;
            choices.insert(0, (Answer::FindUpdates, "Check for updates", secondary));
        }
        dialog_with(ctx, theme, "Libraries", text, &choices, |ui| {
            let area = ScrollArea::vertical().max_height(LIST_HEIGHT);
            area.show(ui, |ui| {
                ui.set_width(ui.available_width());
                for library in &self.available {
                    let is_enabled = enabled.iter().any(|all| all.id == library.id);
                    let mut state = Some(is_enabled);
                    ui.push_id(library.id, |ui| {
                        if checkbox(ui, theme, &library.name, &mut state) {
                            match is_enabled {
                                true => editor.disable_library(library.id),
                                false => editor.enable_library(library),
                            }
                        }
                    });
                }
                for library in missing {
                    let mut state = Some(true);
                    ui.push_id(library.id, |ui| {
                        if checkbox(ui, theme, &library.name, &mut state) {
                            editor.disable_library(library.id);
                        }
                        let text = "Not found in your library folder. What this file uses from \
                                    it keeps working.";
                        ui.label(RichText::new(text).color(theme.text_muted));
                    });
                }
            });
            ui.add_space(space::L);
        })
    }
}
