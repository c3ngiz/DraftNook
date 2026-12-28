//! The layers of the page as a tree (LAY-8). The layer in front is at the top. In an auto
//! layout, it is the first one.

use std::collections::HashSet;

use draftnook_doc::{
    BoardLayer, BoardShape, BooleanOperation, Document, NodeId, NodeKind, PageId, Parent,
};
use draftnook_editor::{Command, Editor};
use draftnook_ui::tokens::{height, radius};
use draftnook_ui::{
    INDENT, Icon, RowAction, Theme, TreeRow, context_menu, fonts, icon_button, rename_field,
    search_field, tree_row, with_button,
};
use eframe::egui::{Color32, CursorIcon, Key, Rect, RichText, ScrollArea, Stroke, StrokeKind, Ui};

use crate::menus;

/// What only the panel knows. It is not part of the document.
#[derive(Default)]
pub struct LayerTree {
    open: HashSet<NodeId>,
    filter: String,
    is_searching: bool,
    /// The search opened just now, and its field gets the focus.
    takes_focus: bool,
    /// To notice when something was selected elsewhere.
    last_selection: Vec<NodeId>,
    /// The layer whose row is being dragged.
    dragged: Option<NodeId>,
    /// The layer whose name is being typed.
    renaming: Option<(NodeId, String)>,
    /// The scroll position and the height of the visible part, from the last frame.
    visible: (f32, f32),
    /// The layer whose row is hovered right now.
    hovered: Option<NodeId>,
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    parent: Parent,
    node: NodeId,
    depth: usize,
    /// `None` for a layer without children.
    open: Option<bool>,
    /// Whether a mask in the same parent cuts it.
    masked: bool,
}

impl LayerTree {
    /// Opens the name of the first selected layer for typing.
    pub fn rename_selected(&mut self, editor: &Editor) {
        self.renaming = editor.selection().first().and_then(|id| {
            let node = editor.document().node(*id)?;
            Some((*id, node.name.clone()))
        });
        // The row must be visible, or else the field is never shown.
        self.filter.clear();
        self.is_searching = false;
        self.last_selection.clear();
    }

    pub fn hovered(&self) -> Option<NodeId> {
        self.hovered
    }

    /// Returns what was chosen in the menu of a layer.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &mut Editor,
        canvas_hovered: Option<NodeId>,
    ) -> Option<Command> {
        self.hovered = None;
        self.header(ui, theme);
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
            let top = ui.max_rect().top();
            let first = visible.start;
            let mut command = None;
            for row in &rows[visible] {
                command = command.or(self.row(ui, theme, editor, row, canvas_hovered));
            }
            if self.dragged.is_some() {
                let offset = first as f32 * height::CONTROL;
                self.drop(ui, theme, editor, &rows, top - offset);
            }
            command
        });
        self.visible = (output.state.clamped_offset().y, output.inner_rect.height());
        output.inner
    }

    /// The title, or the search in its place.
    fn header(&mut self, ui: &mut Ui, theme: &Theme) {
        let was_searching = self.is_searching;
        ui.horizontal(|ui| {
            ui.set_min_height(height::CONTROL);
            if !was_searching {
                ui.label(RichText::new("Layers").font(fonts::semibold(fonts::size::BODY)));
            }
            let field = |ui: &mut Ui| {
                was_searching.then(|| search_field(ui, theme, "Search layers", &mut self.filter))
            };
            let (icon, name) = match was_searching {
                true => (Icon::X, "Close the search"),
                false => (Icon::Search, "Search layers"),
            };
            let button = |ui: &mut Ui| icon_button(ui, theme, icon, name, None, false);
            let (field, button) = with_button(ui, field, button);
            if button.clicked() {
                self.is_searching = !was_searching;
                self.takes_focus = !was_searching;
                self.filter.clear();
                return;
            }
            let Some(field) = field else {
                return;
            };
            if std::mem::take(&mut self.takes_focus) {
                field.request_focus();
                return;
            }
            // With a text in it, it must stay. Otherwise, nobody knows where the other
            // layers are.
            // A press on the button closes it when the button is released.
            let is_left = field.lost_focus() && !button.is_pointer_button_down_on();
            if is_left && self.filter.is_empty() {
                self.is_searching = false;
            }
        });
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &mut Editor,
        row: &Row,
        canvas_hovered: Option<NodeId>,
    ) -> Option<Command> {
        let node = editor.document().node(row.node)?;
        let (visible, locked) = (node.visible, node.locked);
        let actions = [
            RowAction {
                icon: if locked { Icon::Lock } else { Icon::LockOpen },
                name: if locked { "Unlock" } else { "Lock" },
                active: locked,
            },
            RowAction {
                icon: if visible { Icon::Eye } else { Icon::EyeOff },
                name: if visible { "Hide" } else { "Show" },
                active: !visible,
            },
        ];
        let actions = match editor.is_dev_mode() {
            true => &[],
            false => &actions[..],
        };
        let content = TreeRow {
            name: &node.name,
            icon: icon(editor.document(), row.node),
            icon_color: icon_color(theme, editor.document(), row.node),
            depth: row.depth,
            open: row.open,
            selected: editor.selection().contains(&row.node),
            canvas_hovered: canvas_hovered == Some(row.node),
            masked: row.masked,
            muted: !visible,
            actions,
        };
        let result = ui
            .push_id(row.node, |ui| tree_row(ui, theme, &content))
            .inner;
        if result.response.hovered() {
            self.hovered = Some(row.node);
        }
        if result.toggled && !self.open.remove(&row.node) {
            self.open.insert(row.node);
        }
        match result.action {
            Some(0) => editor.set_locked(&[row.node], !locked),
            Some(_) => editor.set_visible(&[row.node], !visible),
            None => {}
        }
        if let Some((node, name)) = &mut self.renaming
            && *node == row.node
        {
            if rename_field(ui, theme, "Layer name", name, result.text)
                && let Some((node, name)) = self.renaming.take()
            {
                editor.rename(node, &name);
            }
            return None;
        }
        if result.response.double_clicked() && editor.is_enabled(Command::Rename) {
            editor.select(row.node);
            self.rename_selected(editor);
        }
        if result.response.drag_started() && !editor.is_dev_mode() {
            self.dragged = Some(row.node);
        }
        if result.response.clicked() {
            if ui.input(|input| input.modifiers.shift || input.modifiers.ctrl) {
                editor.toggle(row.node);
            } else {
                editor.select(row.node);
            }
            // The row is visible already, so nothing has to scroll.
            self.last_selection = editor.selection().to_vec();
        }
        let is_clicked = result.response.secondary_clicked();
        if is_clicked && !editor.selection().contains(&row.node) {
            editor.select(row.node);
            self.last_selection = editor.selection().to_vec();
        }
        let sections = || menus::sections(editor, menus::LAYERS);
        context_menu(ui, theme, &result.response, is_clicked, sections)
    }

    /// Shows where the dragged layer would go, and puts it there when it is released.
    /// `top` is where the first row starts, even if it is scrolled out of view.
    fn drop(&mut self, ui: &Ui, theme: &Theme, editor: &mut Editor, rows: &[Row], top: f32) {
        let (pointer, down) =
            ui.input(|input| (input.pointer.latest_pos(), input.pointer.primary_down()));
        let (Some(node), Some(pointer)) = (self.dragged, pointer) else {
            return;
        };
        // A row that is part of the selection takes the entire selection with it.
        let nodes = if editor.selection().contains(&node) {
            editor.selection().to_vec()
        } else {
            vec![node]
        };
        let place = drop_place(editor.document(), rows, pointer.y - top).filter(|place| {
            let inside = nodes
                .iter()
                .flat_map(|id| editor.document().with_descendants(*id));
            inside
                .into_iter()
                .all(|id| place.parent != Parent::Node(id))
        });
        let cancelled = ui.input(|input| input.key_pressed(Key::Escape));
        if !down || cancelled {
            self.dragged = None;
            if let Some(place) = place
                && !cancelled
            {
                editor.move_layers(&nodes, place.parent, place.index);
            }
            return;
        }
        let Some(place) = place else {
            ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
            return;
        };
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let stroke = Stroke::new(2.0, theme.accent_line);
        let area = ui.max_rect().x_range();
        match place.marker {
            Marker::Line { row, depth } => {
                let y = top + row as f32 * height::CONTROL;
                let left = area.min + depth as f32 * INDENT;
                ui.painter().hline(left..=area.max, y, stroke);
            }
            Marker::Into { row } => {
                let y = top + row as f32 * height::CONTROL;
                let rect = Rect::from_x_y_ranges(area, y..=y + height::CONTROL);
                ui.painter()
                    .rect_stroke(rect, radius::CONTROL, stroke, StrokeKind::Inside);
            }
        }
    }

    fn open_parents(&mut self, document: &Document, node: NodeId) {
        self.open.extend(document.with_parents(node).skip(1));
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
        let mut children = document.children(parent).unwrap_or_default().to_vec();
        let is_mask = |id: &NodeId| {
            let node = document.node(*id);
            node.is_some_and(|node| node.mask.is_some() && node.visible)
        };
        let masked: Vec<_> = match children.iter().position(is_mask) {
            Some(mask) => children[mask + 1..].to_vec(),
            None => vec![],
        };
        if !has_layout(document, parent) {
            children.reverse();
        }
        for id in &children {
            let Some(node) = document.node(*id) else {
                continue;
            };
            let open = !node.children.is_empty() && self.open.contains(id);
            if filter.is_empty() {
                rows.push(Row {
                    parent,
                    node: *id,
                    depth,
                    open: (!node.children.is_empty()).then_some(open),
                    masked: masked.contains(id),
                });
            } else if node.name.to_lowercase().contains(filter) {
                rows.push(Row {
                    parent,
                    node: *id,
                    depth: 0,
                    open: None,
                    masked: false,
                });
            }
            if open || !filter.is_empty() {
                self.add_rows(document, Parent::Node(*id), depth + 1, filter, rows);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DropPlace {
    parent: Parent,
    index: usize,
    marker: Marker,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Marker {
    /// Above the row with this index.
    Line {
        row: usize,
        depth: usize,
    },
    Into {
        row: usize,
    },
}

/// `y` counts from the top of the first row. The upper and lower quarter of a frame mean
/// "next to it", the middle means "into it". Other layers have no middle.
fn drop_place(document: &Document, rows: &[Row], y: f32) -> Option<DropPlace> {
    let last = rows.len().checked_sub(1)?;
    let position = (y / height::CONTROL).clamp(0.0, rows.len() as f32);
    let index = (position as usize).min(last);
    let row = &rows[index];
    let part = position - index as f32;
    let node = document.node(row.node)?;
    let into = |marker| DropPlace {
        parent: Parent::Node(row.node),
        index: node.children.len(),
        marker,
    };
    // The content of an instance comes from its component.
    let has_middle = matches!(
        node.kind,
        NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Group | NodeKind::Boolean { .. }
    ) && document.instance(row.node).is_none();
    if has_middle && (0.25..0.75).contains(&part) {
        return Some(into(Marker::Into { row: index }));
    }
    let below = part >= 0.5;
    if below && row.open == Some(true) && document.instance(row.node).is_none() {
        // The next row is a child of this one.
        let place = into(Marker::Line {
            row: index + 1,
            depth: row.depth + 1,
        });
        return Some(DropPlace {
            index: if node.auto_layout().is_some() {
                0
            } else {
                place.index
            },
            ..place
        });
    }
    if document
        .origin(row.node)
        .is_some_and(|origin| !origin.path.is_empty())
    {
        return None;
    }
    // Rows start with the front layer, but children start with the back one. An auto
    // layout has the same order in both.
    let (_, place) = document.place(row.node)?;
    Some(DropPlace {
        parent: row.parent,
        index: place + usize::from(below == has_layout(document, row.parent)),
        marker: Marker::Line {
            row: index + usize::from(below),
            depth: row.depth,
        },
    })
}

fn has_layout(document: &Document, parent: Parent) -> bool {
    match parent {
        Parent::Node(id) => document
            .node(id)
            .is_some_and(|node| node.auto_layout().is_some()),
        Parent::Page(_) => false,
    }
}

pub fn icon_color(theme: &Theme, document: &Document, id: NodeId) -> Color32 {
    let is_component = document
        .node(id)
        .is_some_and(|node| node.component_set.is_some() || node.component.is_some());
    match is_component || document.instance(id).is_some() {
        true => theme.canvas_component,
        false => theme.text_muted,
    }
}

pub fn icon(document: &Document, id: NodeId) -> Icon {
    let Some(node) = document.node(id) else {
        return Icon::Square;
    };
    if node.component_set.is_some() {
        return Icon::Boxes;
    }
    if node.component.is_some() {
        return Icon::Component;
    }
    if node.mask.is_some() {
        return Icon::VenetianMask;
    }
    if document.instance(id).is_some() {
        return Icon::Diamond;
    }
    match &node.kind {
        NodeKind::Frame { .. } => Icon::Frame,
        NodeKind::Section => Icon::SquareDashed,
        NodeKind::Group => Icon::Group,
        NodeKind::Boolean { operation } => match operation {
            BooleanOperation::Union => Icon::SquaresUnite,
            BooleanOperation::Subtract => Icon::SquaresSubtract,
            BooleanOperation::Intersect => Icon::SquaresIntersect,
            BooleanOperation::Exclude => Icon::SquaresExclude,
        },
        NodeKind::Rectangle if node.assets().next().is_some() => Icon::Image,
        NodeKind::Rectangle => Icon::Square,
        NodeKind::Ellipse { .. } => Icon::Circle,
        NodeKind::Line { .. } => Icon::Minus,
        NodeKind::Polygon { .. } => Icon::Triangle,
        NodeKind::Star { .. } => Icon::Star,
        NodeKind::Path(_) => Icon::Spline,
        NodeKind::Instance(_) => Icon::Diamond,
        NodeKind::Text(_) => Icon::Type,
        NodeKind::Board(BoardLayer::Sticky { .. }) => Icon::StickyNote,
        NodeKind::Board(BoardLayer::Connector(_)) => Icon::Spline,
        NodeKind::Board(BoardLayer::Table(_)) => Icon::Table,
        NodeKind::Board(BoardLayer::Code(_)) => Icon::CodeXml,
        NodeKind::Board(BoardLayer::Shape { shape, .. }) => match shape {
            BoardShape::Rectangle => Icon::Square,
            BoardShape::Rounded => Icon::Squircle,
            BoardShape::Ellipse => Icon::Circle,
            BoardShape::Diamond => Icon::Diamond,
            BoardShape::Triangle => Icon::Triangle,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{AutoLayout, Direction, Node, Op, Prop};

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
    fn the_pointer_decides_about_parent_and_order() {
        let (document, page, [card, title, button, banner]) = example();
        let mut tree = LayerTree::default();
        tree.open_parents(&document, title);
        // The rows are Banner, Card, Button and Title. All of them are frames.
        let rows = tree.rows(&document, page);
        let page = Parent::Page(page);
        for (row, parent, index) in [
            (0.1, page, 2),
            (0.5, Parent::Node(banner), 0),
            (0.9, page, 1),
            (1.1, page, 1),
            (1.5, Parent::Node(card), 2),
            // Below an open row is the place in front of its first child.
            (1.9, Parent::Node(card), 2),
            (2.9, Parent::Node(card), 1),
            (2.5, Parent::Node(button), 0),
            (3.9, Parent::Node(card), 0),
            (9.0, Parent::Node(card), 0),
            (-1.0, page, 2),
        ] {
            let place = drop_place(&document, &rows, row * height::CONTROL).unwrap();
            assert_eq!((place.parent, place.index), (parent, index), "row {row}");
        }
    }

    #[test]
    fn an_auto_layout_is_listed_from_first_to_last() {
        let (mut document, page, [card, title, button, _]) = example();
        let prop = Prop::Layout(Some(AutoLayout::new(Direction::Column)));
        document.apply(Op::Set { node: card, prop }).unwrap();
        let mut tree = LayerTree::default();
        tree.open_parents(&document, title);
        let rows = tree.rows(&document, page);
        // The rows are Banner, Card, Title and Button.
        assert_eq!([rows[2].node, rows[3].node], [title, button]);
        for (row, index) in [(1.9, 0), (2.1, 0), (2.9, 1), (3.1, 1), (3.9, 2), (1.5, 2)] {
            let place = drop_place(&document, &rows, row * height::CONTROL).unwrap();
            assert_eq!(
                (place.parent, place.index),
                (Parent::Node(card), index),
                "row {row}"
            );
        }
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
