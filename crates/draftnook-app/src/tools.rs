//! Checks and helpers for the whole document (S-2, Tools).

use draftnook_editor::{Deletion, Editor};
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, button, section};
use eframe::egui::{RichText, Ui};

pub fn show(ui: &mut Ui, theme: &Theme, editor: &mut Editor) {
    section(ui, theme, "Unused styles", None, |ui| {
        let unused = editor.unused_styles();
        if unused.is_empty() {
            ui.label(RichText::new("Every style is in use").color(theme.text_muted));
            return;
        }
        for style in unused.iter().filter_map(|id| editor.document().style(*id)) {
            ui.label(&style.name);
        }
        ui.add_space(space::XS);
        if button(ui, theme, "Delete unused styles", ButtonKind::Secondary).clicked() {
            let deletions: Vec<_> = unused.into_iter().map(Deletion::Style).collect();
            editor.delete_all(&deletions);
        }
    });
}
