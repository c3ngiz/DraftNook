//! The panel on the right of a whiteboard. It has less than that of a design.

use draftnook_ui::Theme;
use eframe::egui::{ScrollArea, Ui};

use super::paints::{self, Look};
use super::{Requests, align, export, header, typography};
use crate::layer_tree;

pub fn show(ui: &mut Ui, theme: &Theme, look: &mut Look) -> Requests {
    let editor = look.editor;
    let layers = editor.layers();
    let Some(first) = layers.first() else {
        let page = editor.shown().page(editor.page());
        return Requests {
            edit: page.and_then(|page| paints::background(ui, look, page)),
            ..Requests::default()
        };
    };
    let icon = layer_tree::icon(editor.document(), editor.selection()[0]);
    let command = header(ui, theme, editor, &layers, first, icon).or(align(ui, theme, editor));
    let area = ScrollArea::vertical().id_salt(editor.selection());
    let (edit, export) = area
        .show(ui, |ui| {
            let text = typography::show(ui, look, &layers);
            let fills = paints::fills(ui, look, &layers);
            let strokes = paints::strokes(ui, look, &layers);
            let (exports, files) = export::show(ui, theme, editor, &layers);
            (text.or(fills).or(strokes).or(exports), files)
        })
        .inner;
    Requests {
        edit,
        command,
        export,
        stop: look.stop,
        style: look.request.take(),
        ..Requests::default()
    }
}
