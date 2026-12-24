//! The selected points of a path.

use draftnook_doc::MAX_LENGTH;
use draftnook_editor::{Edit, Editor};
use draftnook_ui::{Theme, number_field, section, segmented_control};
use eframe::egui::Ui;

use super::named_row;

/// Only while points of a path are selected.
pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<Edit> {
    let points = editor.selected_points()?;
    let (_, edit) = section(ui, theme, "Points", None, |ui| {
        let mut edit = None;
        ui.columns_const(|columns: &mut [Ui; 2]| {
            for (axis, (ui, label)) in columns.iter_mut().zip(["X", "Y"]).enumerate() {
                if let Some(number) = number_field(ui, theme, label, points.place[axis], "") {
                    let change = |old| number.change.apply(old, &(-MAX_LENGTH..=MAX_LENGTH));
                    let ops = editor.place_points(axis, change).unwrap_or_default();
                    let done = number.done;
                    edit = Some(Edit { ops, done });
                }
            }
        });
        if points.can_be_smooth {
            let mut is_smooth = points.is_smooth;
            let options = [(false, "Corner"), (true, "Smooth")];
            let changed = named_row(ui, "Kind", |ui| {
                segmented_control(ui, theme, &mut is_smooth, &options)
            });
            if changed && let Some(ops) = editor.smooth_points(is_smooth == Some(true)) {
                edit = Some(Edit::finished(ops));
            }
        }
        edit
    });
    edit
}
