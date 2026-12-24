//! The names above sections and frames, unless they lie in a frame.

use std::sync::Arc;

use draftnook_doc::{NodeId, NodeKind};
use draftnook_editor::{Editor, ReadyFrame};
use draftnook_scene::{SceneItem, Siblings};
use draftnook_ui::fonts;
use draftnook_ui::tokens::{Theme, space};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, Galley, Pos2, Rect, Ui, vec2};

use crate::canvas::overlay::position;

pub struct FrameName {
    pub node: NodeId,
    pub rect: Rect,
    text: Arc<Galley>,
    color: Color32,
}

/// `ready` are the frames whose status is shown.
pub fn layout(ui: &Ui, theme: &Theme, editor: &Editor, ready: &[ReadyFrame]) -> Vec<FrameName> {
    let mut items = vec![];
    add_items(editor, editor.scene().top_items(), &mut items);
    let names = items.into_iter().filter_map(|item| {
        let node = editor.document().node(item.node)?;
        let bounds = item.bounds();
        let left = position(ui, editor, bounds.origin());
        let width = bounds.width() * editor.view.zoom();
        let font = fonts::regular(fonts::size::LABEL);
        let color = match editor.is_component(item.node) {
            true => theme.canvas_component,
            false => theme.canvas_text,
        };
        let ready = ready.iter().find(|ready| ready.node == item.node);
        let text = match ready.map(|ready| ready.changed) {
            None => node.name.clone(),
            Some(false) => format!("{} · Ready", node.name),
            Some(true) => format!("{} · Changed", node.name),
        };
        let format = TextFormat::simple(font, color);
        let mut job = LayoutJob::single_section(text, format);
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
            color,
        })
    });
    names.collect()
}

fn add_items<'a>(editor: &'a Editor, all: Siblings<'a>, items: &mut Vec<&'a SceneItem>) {
    for (index, item) in all {
        let kind = editor.document().node(item.node).map(|node| &node.kind);
        if let Some(NodeKind::Frame { .. } | NodeKind::Section) = kind {
            items.push(item);
        }
        if let Some(NodeKind::Section) = kind {
            add_items(editor, editor.scene().children(index), items);
        }
    }
}

pub fn show(ui: &Ui, names: &[FrameName]) {
    for name in names {
        let text = Arc::clone(&name.text);
        ui.painter().galley(name.rect.min, text, name.color);
    }
}

pub fn at(names: &[FrameName], pointer: Pos2) -> Option<&FrameName> {
    names.iter().rev().find(|name| name.rect.contains(pointer))
}
