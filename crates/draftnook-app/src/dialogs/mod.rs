//! Windows in front of the editor that ask or show something.

pub mod agents;
mod comparison;
pub mod deleting;
pub mod google_drive;
pub mod libraries;
pub mod missing_fonts;
pub mod publish;
pub mod renaming;
pub mod settings;
pub mod shortcuts;
pub mod simplify;
pub mod tokens;
pub mod updates;

use draftnook_ui::tokens::space;
use eframe::egui::{ScrollArea, Ui};

/// A list in a dialog, with some space before the buttons.
fn scroll_list(ui: &mut Ui, height: f32, content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().max_height(height).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
    ui.add_space(space::L);
}
