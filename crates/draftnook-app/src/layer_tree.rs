//! The layers of the page as a tree (LAY-8). The layer in front is at the top.

use std::collections::HashSet;

use draftnook_doc::{Document, NodeId, NodeKind, PageId, Parent};
use draftnook_editor::Editor;
use draftnook_ui::tokens::height;
use draftnook_ui::{Icon, Theme, TreeRow, search_field, tree_row};
use eframe::egui::{ScrollArea, Ui};

/// What only the panel knows. It is not part of the document.
#[derive(Default)]
pub struct LayerTree {
    open: HashSet<NodeId>,
    filter: String,
    /// To notice when something was selected elsewhere.
    last_selection: Vec<NodeId>,
    /// The scroll position and the height of the visible part, from the last frame.
    visible: (f32, f32),
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    node: NodeId,
    depth: usize,
    /// `None` for a layer without children.
    open: Option<bool>,
}

impl LayerTree {
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor) {
        search_field(ui, theme, "Search layers", &mut self.filter);
        let mut scroll_to = None;
        if self.last_selection != editor.selection() {
            self.last_selection = editor.selection().to_vec();
            scroll_to = self.last_selection.first().copied();
            if let Some(node) = scroll_to {
                self.open_parents(editor.document(), node);
            }
        }

        let rows = self.rows(editor.document(), editor.page());
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = ScrollArea::vertical().auto_shrink(false);
        let (offset, visible_height) = self.visible;
        let index = rows.iter().position(|row| Some(row.node) == scroll_to);
        if let Some(index) = index {
            let top = index as f32 * height::CONTROL;
            if top < offset || top + height::CONTROL > offset + visible_height {
                area = area.vertical_scroll_offset((top - visible_height / 2.0).max(0.0));
            }
        }
        // Only the visible rows are drawn, so a thousand layers cost nothing extra.
        let output = area.show_rows(ui, height::CONTROL, rows.len(), |ui, visible| {
            for row in &rows[visible] {
                self.row(ui, theme, editor, row);
            }
        });
        self.visible = (output.state.clamped_offset().y, output.inner_rect.height());
    }

    fn row(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor, row: &Row) {
        let Some(node) = editor.document().node(row.node) else {
            return;
        };
        let content = TreeRow {
            name: &node.name,
            icon: icon(node.kind),
            depth: row.depth,
            open: row.open,
            selected: editor.selection().contains(&row.node),
        };
        let result = ui
            .push_id(row.node, |ui| tree_row(ui, theme, &content))
            .inner;
        if result.toggled && !self.open.remove(&row.node) {
            self.open.insert(row.node);
        }
        if result.response.clicked() {
            editor.select(row.node);
            // The row is visible already, so nothing has to scroll.
            self.last_selection = editor.selection().to_vec();
        }
    }

    fn open_parents(&mut self, document: &Document, node: NodeId) {
        let mut node = document.node(node);
        while let Some(Parent::Node(parent)) = node.map(|node| node.parent) {
            self.open.insert(parent);
            node = document.node(parent);
        }
    }

    fn rows(&self, document: &Document, page: PageId) -> Vec<Row> {
        let filter = self.filter.trim().to_lowercase();
        let mut rows = vec![];
        self.add_rows(document, Parent::Page(page), 0, &filter, &mut rows);
        rows
    }

    /// With a filter, the rows are a flat list of all layers with a matching name.
    fn add_rows(
        &self,
        document: &Document,
        parent: Parent,
        depth: usize,
        filter: &str,
        rows: &mut Vec<Row>,
    ) {
        for id in document.children(parent).unwrap_or_default().iter().rev() {
            let Some(node) = document.node(*id) else {
                continue;
            };
            let open = !node.children.is_empty() && self.open.contains(id);
            if filter.is_empty() {
                rows.push(Row {
                    node: *id,
                    depth,
                    open: (!node.children.is_empty()).then_some(open),
                });
            } else if node.name.to_lowercase().contains(filter) {
                rows.push(Row {
                    node: *id,
                    depth: 0,
                    open: None,
                });
            }
            if open || !filter.is_empty() {
                self.add_rows(document, Parent::Node(*id), depth + 1, filter, rows);
            }
        }
    }
}

fn icon(kind: NodeKind) -> Icon {
    match kind {
        NodeKind::Frame { .. } => Icon::Frame,
        NodeKind::Rectangle => Icon::Square,
        NodeKind::Ellipse { .. } => Icon::Circle,
        NodeKind::Line { .. } => Icon::Minus,
        NodeKind::Polygon { .. } => Icon::Triangle,
        NodeKind::Star { .. } => Icon::Star,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::Node;
    use draftnook_doc::kurbo::Rect;

    /// A page with the frame "Card", which holds "Title" and "Button", and a "Banner" in
    /// front of it.
    fn example() -> (Document, PageId, [NodeId; 4]) {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let mut add = |parent, name| {
            let node = Node::frame(parent, name, Rect::new(0.0, 0.0, 10.0, 10.0));
            document.add_node(node).unwrap()
        };
        let card = add(Parent::Page(page), "Card");
        let title = add(Parent::Node(card), "Title");
        let button = add(Parent::Node(card), "Button");
        let banner = add(Parent::Page(page), "Banner");
        (document, page, [card, title, button, banner])
    }

    #[test]
    fn rows_start_with_the_front_layer_and_show_open_ones() {
        let (document, page, [card, title, button, banner]) = example();
        let mut tree = LayerTree::default();
        let nodes = |tree: &LayerTree| -> Vec<_> {
            let rows = tree.rows(&document, page);
            rows.iter().map(|row| (row.node, row.depth)).collect()
        };
        assert_eq!(nodes(&tree), [(banner, 0), (card, 0)]);
        tree.open_parents(&document, title);
        let all = [(banner, 0), (card, 0), (button, 1), (title, 1)];
        assert_eq!(nodes(&tree), all);
    }

    #[test]
    fn the_filter_also_finds_layers_in_closed_parents() {
        let (document, page, [_, title, ..]) = example();
        let tree = LayerTree {
            filter: " TIT".to_owned(),
            ..Default::default()
        };
        let rows = tree.rows(&document, page);
        assert_eq!(rows.iter().map(|row| row.node).collect::<Vec<_>>(), [title]);
    }
}
