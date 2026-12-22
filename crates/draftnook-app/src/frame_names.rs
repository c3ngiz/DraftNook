//! The names above the frames that lie directly on the page.

use std::sync::Arc;

use draftnook_doc::{NodeId, NodeKind};
use draftnook_editor::Editor;
use draftnook_ui::fonts;
use draftnook_ui::tokens::{Theme, space};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Galley, Pos2, Rect, Ui, vec2};

use crate::overlay::position;

pub struct FrameName {
    pub node: NodeId,
    pub rect: Rect,
    text: Arc<Galley>,
}

pub fn layout(ui: &Ui, theme: &Theme, editor: &Editor) -> Vec<FrameName> {
    let items = editor.scene().top_items();
    let names = items.filter_map(|(_, item)| {
        let node = editor.document().node(item.node)?;
        if !matches!(node.kind, NodeKind::Frame { .. }) {
            return None;
        }
        let bounds = item.bounds();
        let left = position(ui, editor, bounds.origin());
        let width = bounds.width() * editor.view.zoom();
        let font = fonts::regular(fonts::size::LABEL);
        let mut job = LayoutJob::single_section(
            node.name.clone(),
            TextFormat::simple(font, theme.canvas_text),
        );
        // Longer names end with "…".
        job.wrap.max_width = width as f32;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let text = ui.painter().layout_job(job);
        let rect = Rect::from_min_size(left - vec2(0.0, text.size().y + space::XS), text.size());
        Some(FrameName {
            node: item.node,
            rect,
            text,
        })
    });
    names.collect()
}

pub fn show(ui: &Ui, theme: &Theme, names: &[FrameName]) {
    for name in names {
        let text = Arc::clone(&name.text);
        ui.painter().galley(name.rect.min, text, theme.canvas_text);
    }
}

pub fn at(names: &[FrameName], pointer: Pos2) -> Option<&FrameName> {
    names.iter().rev().find(|name| name.rect.contains(pointer))
}
