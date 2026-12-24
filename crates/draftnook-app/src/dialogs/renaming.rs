//! Gives new names to all selected layers.

use draftnook_editor::{Editor, Renaming};
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, dialog_with, live_field, number_field, segmented_control};
use eframe::egui::{Context, Label, ScrollArea, TextStyle, Ui};

const LIST_HEIGHT: f32 = 160.0;

pub struct RenamingDialog {
    renaming: Renaming,
    /// The first number before it was dragged.
    old_start: u32,
}

impl RenamingDialog {
    pub fn new() -> Self {
        let renaming = Renaming {
            pattern: "{name} {n}".to_owned(),
            start: 1,
            ..Renaming::default()
        };
        Self {
            old_start: renaming.start,
            renaming,
        }
    }

    /// Returns whether the dialog is done.
    pub fn show(&mut self, ctx: &Context, theme: &Theme, editor: &mut Editor) -> bool {
        let names = editor.new_names(&self.renaming);
        let choices = [
            (true, "Rename", ButtonKind::Primary),
            (false, "Cancel", ButtonKind::Secondary),
        ];
        let title = format!("Rename {} layers", names.len());
        let text = "{n} stands for a number, and {name} for the old name.";
        let answer = dialog_with(ctx, theme, &title, text, &choices, |ui| {
            self.fields(ui, theme);
            ui.add_space(space::M);
            ui.weak("New names");
            let area = ScrollArea::vertical().max_height(LIST_HEIGHT);
            let height = ui.text_style_height(&TextStyle::Body);
            area.show_rows(ui, height, names.len(), |ui, rows| {
                ui.set_width(ui.available_width());
                for (_, _, new) in &names[rows] {
                    ui.add(Label::new(new).truncate());
                }
            });
            ui.add_space(space::L);
        });
        if answer == Some(true) {
            editor.rename_layers(&self.renaming);
        }
        answer.is_some()
    }

    fn fields(&mut self, ui: &mut Ui, theme: &Theme) {
        let renaming = &mut self.renaming;
        ui.weak("Replace");
        live_field(ui, theme, "The whole name", &mut renaming.search);
        ui.add_space(space::S);
        ui.weak("With");
        live_field(ui, theme, "Nothing", &mut renaming.pattern);
        ui.add_space(space::S);
        ui.columns_const(|[left, right]| {
            left.weak("First number");
            let start = Some(f64::from(renaming.start));
            if let Some(edit) = number_field(left, theme, "Start", start, "") {
                let start = edit.change.apply(self.old_start.into(), &(0.0..=1e6));
                renaming.start = start.round() as u32;
                if edit.done {
                    self.old_start = renaming.start;
                }
            }
            right.weak("Count from");
            let mut from_bottom = Some(renaming.from_bottom);
            let options = [(false, "Top"), (true, "Bottom")];
            if segmented_control(right, theme, &mut from_bottom, &options) {
                renaming.from_bottom = from_bottom.unwrap_or_default();
            }
        });
    }
}
