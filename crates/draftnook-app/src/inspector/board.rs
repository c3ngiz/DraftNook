//! The panel on the right of a whiteboard. It has less than that of a design.

use draftnook_doc::{Color, Fill, LineEnd, Node, NodeKind, Prop};
use draftnook_editor::{Edit, INK_COLORS, Ink, Layers, NOTE_COLORS};
use draftnook_ui::{Theme, color_swatches, section, segmented_control, toggle};
use eframe::egui::{ScrollArea, Ui};

use super::paints::{self, Look};
use super::{Requests, align, export, header, typography};
use crate::layer_tree;

pub fn show(ui: &mut Ui, theme: &Theme, look: &mut Look) -> Requests {
    let editor = look.editor;
    if let Some(old) = editor.ink() {
        return Requests {
            ink: ink(ui, theme, old),
            ..Requests::default()
        };
    }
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
            let color = colors(ui, theme, &layers);
            let text = match layers.all(|node| matches!(node.kind, NodeKind::Board(_))) {
                true => typography::on_board(ui, look, &layers),
                false => typography::show(ui, look, &layers),
            };
            let arrows = arrows(ui, theme, &layers);
            // A line has no area.
            let is_line = layers.all(|node| node.connector().is_some());
            let fills = match is_line {
                true => None,
                false => paints::fills(ui, look, &layers),
            };
            let strokes = paints::strokes(ui, look, &layers);
            let (exports, files) = export::show(ui, theme, editor, &layers);
            (
                color.or(text).or(arrows).or(fills).or(strokes).or(exports),
                files,
            )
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

/// The colors for notes and shapes. The list of fills below allows all others.
fn colors(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| node.fills.len() == 1) {
        return None;
    }
    let common = layers.common(|node| node.fills.first().and_then(Fill::color));
    let is_section = layers.all(|node| node.kind == NodeKind::Section);
    section(ui, theme, "Color", None, |ui| {
        let colors = NOTE_COLORS.map(|(name, color)| {
            let color = paints::rgba(color);
            // Notes must stay visible in a section of the same color.
            let light = color.map(|part| 1.0 - (1.0 - part) * 0.4);
            (name, if is_section { light } else { color })
        });
        let white = ("White", [1.0; 4]);
        let colors: Vec<_> = colors.into_iter().chain([white]).collect();
        let chosen = color_swatches(ui, theme, &colors, common.flatten().map(paints::rgba))?;
        let fills = vec![Fill::solid(Color::new(chosen))];
        Some(Edit {
            ops: layers.change(|_| vec![Prop::Fills(fills.clone())]),
            done: true,
        })
    })
    .1
}

/// The ends of connectors. `None` for all other layers.
fn arrows(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| node.connector().is_some()) {
        return None;
    }
    section(ui, theme, "Arrows", None, |ui| {
        let rows = ["At the start", "At the end"].into_iter().enumerate();
        let edits = rows.map(|(index, name)| {
            let mut state = layers.common(|node| {
                let connector = node.connector();
                connector.is_some_and(|line| line.caps[index] == LineEnd::Arrow)
            });
            if !toggle(ui, theme, name, &mut state) {
                return None;
            }
            let cap = match state {
                Some(true) => LineEnd::Arrow,
                _ => LineEnd::Plain,
            };
            let change = |node: &Node| {
                let mut node = node.clone();
                if let Some(connector) = node.connector_mut() {
                    connector.caps[index] = cap;
                }
                vec![Prop::Kind(node.kind)]
            };
            Some(Edit {
                ops: layers.change(change),
                done: true,
            })
        });
        edits.fold(None, Option::or)
    })
    .1
}

/// Shown instead of the selection while a pen is chosen.
fn ink(ui: &mut Ui, theme: &Theme, old: Ink) -> Option<Ink> {
    let mut ink = old;
    section(ui, theme, "Ink", None, |ui| {
        let colors = INK_COLORS.map(|(name, color)| (name, paints::rgba(color)));
        if let Some(color) = color_swatches(ui, theme, &colors, Some(paints::rgba(ink.color))) {
            ink.color = Color::new(color);
        }
    });
    section(ui, theme, "Width", None, |ui| {
        let widths = [(4.0, "4"), (8.0, "8"), (16.0, "16"), (32.0, "32")];
        let mut width = Some(ink.width);
        segmented_control(ui, theme, &mut width, &widths);
        ink.width = width.unwrap_or(ink.width);
    });
    (ink != old).then_some(ink)
}
