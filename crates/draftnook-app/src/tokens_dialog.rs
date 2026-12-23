//! Shows what design tokens would change, before the file takes them over.

use std::path::PathBuf;

use draftnook_doc::Collection;
use draftnook_editor::Editor;
use draftnook_file::{TokenFile, TokenImport, import_tokens};
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, dialog, dialog_with};
use eframe::egui::{Context, RichText, ScrollArea};

use crate::updates_dialog::{Row, changed_values, show_rows};

const LIST_HEIGHT: f32 = 380.0;
/// Tokens are far below this. It stops somebody who chose the wrong file.
const MAX_BYTES: u64 = 20_000_000;

pub struct TokensDialog {
    import: TokenImport,
    /// The changed values, for each collection that has some.
    changes: Vec<(String, Vec<Row>)>,
}

impl TokensDialog {
    /// An error is a sentence to show.
    pub fn read(paths: &[PathBuf], editor: &Editor) -> Result<Self, String> {
        let mut files = vec![];
        for path in paths {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let size = std::fs::metadata(path).map(|data| data.len());
            if size.is_ok_and(|size| size > MAX_BYTES) {
                return Err(format!("{name} is too large. The limit is 20 MB."));
            }
            let text = std::fs::read_to_string(path);
            let stem = name.strip_suffix(".json").unwrap_or(&name);
            files.push(TokenFile {
                name: stem.strip_suffix(".tokens").unwrap_or(stem).to_owned(),
                text: text.map_err(|error| format!("{name} could not be read: {error}."))?,
            });
        }
        let old = editor.source();
        let import = import_tokens(old, &files).map_err(|error| error.to_string())?;
        let new = &import.document;
        let changes = new.collections().iter().filter_map(|collection| {
            let empty = Collection {
                modes: vec![],
                variables: vec![],
                ..collection.clone()
            };
            let mut all = old.collections().iter();
            let before = all.find(|all| all.id == collection.id);
            let rows = changed_values([(old, before.unwrap_or(&empty)), (new, collection)]);
            (!rows.is_empty()).then(|| (collection.name.clone(), rows))
        });
        Ok(Self {
            changes: changes.collect(),
            import,
        })
    }

    /// Returns whether the dialog is done.
    pub fn show(&self, ctx: &Context, theme: &Theme, editor: &mut Editor) -> bool {
        let title = "Import variables";
        let unsupported = Vec::from_iter(self.import.unsupported.iter().map(String::as_str));
        let left_out = match unsupported.is_empty() {
            true => String::new(),
            false => format!("\nNot supported and left out: {}.", unsupported.join(", ")),
        };
        let is_same = self.import.document.collections() == editor.source().collections();
        if is_same {
            let text = format!("The files contain nothing new.{left_out}");
            let choices = [((), "Close", ButtonKind::Secondary)];
            return dialog(ctx, theme, title, &text, &choices).is_some();
        }
        let text = match self.changes.is_empty() {
            true => "All values stay the same, but some point to other variables.",
            false => "These values are new or different.",
        };
        let text = format!("{text}{left_out}");
        let choices = [
            (true, "Import", ButtonKind::Primary),
            (false, "Cancel", ButtonKind::Secondary),
        ];
        let answer = dialog_with(ctx, theme, title, &text, &choices, |ui| {
            let area = ScrollArea::vertical().max_height(LIST_HEIGHT);
            area.show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (name, rows) in &self.changes {
                    ui.label(RichText::new(name).strong());
                    show_rows(ui, theme, rows);
                    ui.add_space(space::M);
                }
            });
            ui.add_space(space::L);
        });
        if answer == Some(true) {
            editor.take_collections(&self.import.document);
        }
        answer.is_some()
    }
}
