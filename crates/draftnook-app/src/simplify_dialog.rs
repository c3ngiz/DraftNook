//! Removes points from paths that have more than they need.

use draftnook_editor::{Edit, Editor, Simplified};
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, dialog_with, number_field};
use eframe::egui::Context;

pub struct SimplifyDialog {
    tolerance: f64,
    /// Before it was dragged.
    old_tolerance: f64,
    /// For the current tolerance, because the calculation can take a moment.
    result: Simplified,
}

impl SimplifyDialog {
    pub fn new(editor: &Editor) -> Self {
        let tolerance = 0.5;
        Self {
            tolerance,
            old_tolerance: tolerance,
            result: editor.simplify(tolerance),
        }
    }

    /// Returns whether the dialog is done.
    pub fn show(&mut self, ctx: &Context, theme: &Theme, editor: &mut Editor) -> bool {
        let choices = [
            (true, "Simplify", ButtonKind::Primary),
            (false, "Cancel", ButtonKind::Secondary),
        ];
        let text = "The new shape may be this many pixels away from the old one.";
        let answer = dialog_with(ctx, theme, "Simplify path", text, &choices, |ui| {
            let shown = Some(self.tolerance);
            if let Some(edit) = number_field(ui, theme, "Tolerance", shown, "px") {
                let new = edit.change.apply(self.old_tolerance, &(0.01..=100.0));
                if new != self.tolerance {
                    self.tolerance = new;
                    self.result = editor.simplify(new);
                }
                if edit.done {
                    self.old_tolerance = new;
                }
            }
            ui.add_space(space::S);
            let [old, new] = self.result.points;
            ui.label(format!("{old} points become {new}."));
            ui.add_space(space::L);
        });
        if answer == Some(true) {
            let ops = std::mem::take(&mut self.result.ops);
            editor.edit(Some(Edit { ops, done: true }));
        }
        answer.is_some()
    }
}
