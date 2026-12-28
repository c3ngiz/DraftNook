//! The names above sections and frames, unless they lie in a frame.

use std::sync::Arc;

use draftnook_doc::{NodeId, NodeKind, PageId};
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

/// The layer ID in the same format that MCP tools expect, e.g. `302`.
pub fn layer_id(id: NodeId) -> String {
    serde_json::to_string(&id).unwrap_or_default()
}

/// The page ID in the same format that MCP tools expect, e.g. `p1`.
pub fn page_id(id: PageId) -> String {
    let number = serde_json::to_string(&id).unwrap_or_default();
    format!("p{number}")
}

/// Copies a clear identifier for the currently selected layer(s) or open page so an LLM
/// using DraftNook MCP can locate it directly without searching.
pub fn llm_identifier(editor: &Editor, design_name: &str) -> String {
    let document = editor.document();
    let selected: Vec<_> = editor
        .selection()
        .iter()
        .filter_map(|id| {
            let name = document.node(*id).map(|node| node.name.as_str())?;
            Some(format!("{name} (#{})", layer_id(*id)))
        })
        .collect();
    if !selected.is_empty() {
        return format!("{design_name} · {}", selected.join(", "));
    }
    let id = editor.page();
    let page_name = document
        .page(id)
        .map(|page| page.name.as_str())
        .unwrap_or("Page");
    format!("{design_name} · {page_name} ({})", page_id(id))
}

/// `ready` are the frames whose status is shown.
pub fn layout(
    ui: &Ui,
    theme: &Theme,
    editor: &Editor,
    ready: &[ReadyFrame],
    hovered: Option<NodeId>,
) -> Vec<FrameName> {
    let mut items = vec![];
    add_items(editor, editor.scene().top_items(), &mut items);
    let names = items.into_iter().filter_map(|item| {
        let node = editor.document().node(item.node)?;
        let bounds = item.bounds();
        let left = position(ui, editor, bounds.origin());
        let width = bounds.width() * editor.view.zoom();
        let font = fonts::regular(fonts::size::LABEL);
        let is_hovered = hovered == Some(item.node) || editor.selection().contains(&item.node);
        let color = if editor.is_component(item.node) {
            theme.canvas_component
        } else if is_hovered {
            theme.canvas_selection
        } else {
            theme.canvas_text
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

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect as DocRect;
    use draftnook_doc::{Color, Document, Node, Parent};

    #[test]
    fn llm_identifier_formats_selected_layer_and_page_fallback() {
        let mut document = Document::new();
        let page = document.add_page("App screens");
        let node = Node::rectangle(
            Parent::Page(page),
            "screens/dashboard/show.vue",
            DocRect::ZERO,
            Color::hex(0),
        );
        let id = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);

        assert_eq!(
            llm_identifier(&editor, "Design System"),
            format!("Design System · App screens ({})", page_id(page))
        );

        editor.select(id);
        assert_eq!(
            llm_identifier(&editor, "Design System"),
            format!(
                "Design System · screens/dashboard/show.vue (#{})",
                layer_id(id)
            )
        );
    }
}
