//! Publishes the file as a library, after showing what other files will get.

use draftnook_doc::{Document, FileId, ItemKind, Library};
use draftnook_file::FileError;
use draftnook_library::{Change, differences, load, publish, snapshot};
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, dialog, dialog_with};
use eframe::egui::{Context, RichText, ScrollArea, Ui};
use std::path::{Path, PathBuf};

const LIST_HEIGHT: f32 = 280.0;

pub struct PublishDialog {
    folder: PathBuf,
    new: Library,
    previous: Option<Library>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    Publish,
    /// For a copy of a library, which has the ID of the original.
    PublishAsNew,
    Close,
}

impl PublishDialog {
    pub fn new(
        folder: &Path,
        document: &Document,
        id: FileId,
        name: &str,
    ) -> Result<Self, FileError> {
        let previous = load(folder, id)?;
        Ok(Self {
            folder: folder.to_owned(),
            new: snapshot(document, id, name, previous.as_ref())?,
            previous,
        })
    }

    pub fn publish(&self) -> Result<(), FileError> {
        publish(&self.folder, &self.new)
    }

    pub fn show(&self, ctx: &Context, theme: &Theme) -> Option<Answer> {
        const CLOSE: (Answer, &str, ButtonKind) = (Answer::Close, "Close", ButtonKind::Secondary);
        let changes = differences(self.previous.as_ref(), &self.new);
        if self.previous.is_none() && changes.is_empty() {
            let text = "This file has no components, styles or variables yet.";
            return dialog(ctx, theme, "Nothing to publish", text, &[CLOSE]);
        }
        let old_name = self.previous.as_ref().map(|library| &library.name);
        let is_renamed = old_name.is_some_and(|name| *name != self.new.name);
        if changes.is_empty() && !is_renamed {
            let text = format!("Version {} has everything.", self.new.version - 1);
            return dialog(ctx, theme, "No changes to publish", &text, &[CLOSE]);
        }
        let title = format!("Publish “{}”", self.new.name);
        let text = match old_name {
            Some(name) if is_renamed => format!(
                "This library was “{name}” before. If this file is a copy, publish it as a new \
                 library, so that the original keeps its place."
            ),
            _ => "Files that use this library can take over these changes.".to_owned(),
        };
        let mut choices = vec![(Answer::Publish, "Publish", ButtonKind::Primary)];
        if is_renamed {
            let secondary = ButtonKind::Secondary;
            choices.push((Answer::PublishAsNew, "New library", secondary));
        }
        choices.push((Answer::Close, "Cancel", ButtonKind::Secondary));
        dialog_with(ctx, theme, &title, &text, &choices, |ui| {
            let area = ScrollArea::vertical().max_height(LIST_HEIGHT);
            area.show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (change, title) in [
                    (Change::New, "New"),
                    (Change::Changed, "Changed"),
                    (Change::Removed, "Removed"),
                ] {
                    let items = changes.iter().filter(|(other, _)| *other == change);
                    let items: Vec<_> = items.map(|(_, item)| *item).collect();
                    if !items.is_empty() {
                        ui.label(RichText::new(title).color(theme.text_muted));
                    }
                    for item in items {
                        row(ui, theme, &item.name, item.kind);
                    }
                }
            });
            ui.add_space(space::L);
        })
    }
}

fn row(ui: &mut Ui, theme: &Theme, name: &str, kind: ItemKind) {
    ui.horizontal(|ui| {
        ui.label(name);
        ui.label(RichText::new(kind_name(kind)).color(theme.text_muted));
    });
}

pub fn kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Component => "component",
        ItemKind::Style => "style",
        ItemKind::Collection => "variables",
    }
}
