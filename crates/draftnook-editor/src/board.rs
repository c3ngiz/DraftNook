//! What is different on a whiteboard.

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{
    BoardLayer, BoardShape, CodeBlock, CodeLanguage, Color, Document, DocumentKind, Node, NodeId,
    NodeKind, Op, OpError, Parent, Prop, Stroke, StrokePosition, Subtree, Table, TableEdit,
};

use draftnook_scene::SceneItem;

use crate::gesture::{INK, Tool};
use crate::{Command, Editor};

/// The width of a new note.
const NOTE_SIZE: f64 = 160.0;
const CODE_FILL: Color = Color::hex(0x24232A);
/// What the Tab key adds to code.
const CODE_TAB: &str = "    ";
const SHAPE_FILL: Color = Color::hex(0xFFFFFF);
/// Between a note and the next one.
const NOTE_GAP: f64 = 16.0;
/// The first one is for new notes.
pub const NOTE_COLORS: [(&str, Color); 8] = [
    ("Yellow", Color::hex(0xFFE08A)),
    ("Orange", Color::hex(0xFFC48A)),
    ("Red", Color::hex(0xFFB3A8)),
    ("Pink", Color::hex(0xFBC1DE)),
    ("Purple", Color::hex(0xD8C7FA)),
    ("Blue", Color::hex(0xB5D8FB)),
    ("Green", Color::hex(0xBFE8B4)),
    ("Gray", Color::hex(0xDEDBD3)),
];

impl Command {
    pub(crate) fn table_edit(self) -> Option<TableEdit> {
        Some(match self {
            Self::AddRow => TableEdit::AddRow,
            Self::AddColumn => TableEdit::AddColumn,
            Self::MoveRowUp => TableEdit::MoveRowUp,
            Self::MoveRowDown => TableEdit::MoveRowDown,
            Self::MoveColumnLeft => TableEdit::MoveColumnLeft,
            Self::MoveColumnRight => TableEdit::MoveColumnRight,
            Self::RemoveRow => TableEdit::RemoveRow,
            Self::RemoveColumn => TableEdit::RemoveColumn,
            _ => return None,
        })
    }

    /// Whether it exists in this kind of document. Menus leave out all others.
    pub fn works_on(self, kind: DocumentKind) -> bool {
        let is_for_design = matches!(
            self,
            Self::Variables
                | Self::PublishLibrary
                | Self::Libraries
                | Self::ExportVariables
                | Self::ImportVariables
                | Self::Find
                | Self::Present
                | Self::DevMode
                | Self::ExportPdf
                | Self::CopyAsCss
                | Self::WrapInFrame
                | Self::Union
                | Self::Subtract
                | Self::Intersect
                | Self::Exclude
                | Self::ToggleMask
                | Self::Flatten
                | Self::OutlineStrokes
                | Self::ConvertText
                | Self::JoinPoints
                | Self::AddAutoLayout
                | Self::RemoveAutoLayout
                | Self::CreateComponent
                | Self::CombineVariants
                | Self::GoToComponent
                | Self::ResetInstance
                | Self::DetachInstance
                | Self::RestoreComponent
                | Self::FillWithPattern
                | Self::SelectSameStyle
                | Self::SelectSameComponent
                | Self::ScaleTool
                | Self::FrameTool
                | Self::PenTool
                | Self::PencilTool
                | Self::BucketTool
                | Self::LineTool
                | Self::ArrowTool
                | Self::StarTool
        );
        let is_for_board = matches!(
            self,
            Self::StickyTool
                | Self::RoundedTool
                | Self::DiamondTool
                | Self::ConnectorTool
                | Self::MarkerTool
                | Self::HighlighterTool
                | Self::EraserTool
                | Self::StampTool
                | Self::TableTool
                | Self::CodeTool
        );
        let is_for_board = is_for_board || self.table_edit().is_some();
        // A deck has one page, and nobody builds an app from it.
        let is_not_for_deck = matches!(
            self,
            Self::AddPage
                | Self::DuplicatePage
                | Self::DeletePage
                | Self::RenamePage
                | Self::DevMode
                | Self::CopyAsCss
                | Self::ExportPdf
        );
        let is_for_deck = matches!(
            self,
            Self::AddSlide | Self::ExportSlides | Self::ExportSlide
        );
        match kind {
            DocumentKind::Design => !is_for_board && !is_for_deck,
            DocumentKind::Board => !is_for_design && !is_for_deck,
            DocumentKind::Deck => !is_for_board && !is_not_for_deck,
        }
    }
}

/// The size of what a click with this tool creates on a board.
pub(crate) fn click_size(tool: Tool) -> Option<Size> {
    match tool {
        Tool::Sticky => Some(Size::new(NOTE_SIZE, NOTE_SIZE)),
        Tool::Table => Some(Size::new(480.0, 120.0)),
        Tool::Code => Some(Size::new(360.0, 50.0)),
        Tool::Rectangle | Tool::Rounded => Some(Size::new(140.0, 80.0)),
        Tool::Ellipse | Tool::Diamond | Tool::Polygon => Some(Size::new(160.0, 120.0)),
        _ => None,
    }
}

/// What this tool draws on a board. `None` if it is the same as in a design.
pub(crate) fn board_layer(tool: Tool, parent: Parent, area: Rect) -> Option<Node> {
    if tool == Tool::Code {
        let layer = BoardLayer::Code(CodeBlock::new(CodeLanguage::JavaScript));
        let (name, kind) = (layer.name(), NodeKind::Board(layer));
        return Some(Node::shape(parent, name, area, CODE_FILL, kind));
    }
    if tool == Tool::Table {
        let layer = BoardLayer::Table(Table::new(3, 3));
        return Some(Node {
            strokes: vec![Stroke {
                // The lines between the cells have two sides.
                position: StrokePosition::Center,
                ..Stroke::border(INK, 1.0)
            }],
            ..Node::shape(
                parent,
                layer.name(),
                area,
                SHAPE_FILL,
                NodeKind::Board(layer),
            )
        });
    }
    let shape = match tool {
        // A square, unless the area is much wider than high.
        Tool::Sticky => {
            let layer = BoardLayer::sticky(area.width() > 1.5 * area.height());
            let (name, color) = (layer.name(), NOTE_COLORS[0].1);
            return Some(Node::shape(
                parent,
                name,
                area,
                color,
                NodeKind::Board(layer),
            ));
        }
        Tool::Rectangle => BoardShape::Rectangle,
        Tool::Rounded => BoardShape::Rounded,
        Tool::Ellipse => BoardShape::Ellipse,
        Tool::Diamond => BoardShape::Diamond,
        Tool::Polygon => BoardShape::Triangle,
        _ => return None,
    };
    let layer = BoardLayer::shape(shape);
    let name = layer.name();
    Some(Node {
        strokes: vec![Stroke::border(INK, 1.5)],
        ..Node::shape(parent, name, area, SHAPE_FILL, NodeKind::Board(layer))
    })
}

impl Editor {
    /// Which text of a layer is at this point, see `NodeKind::texts`.
    pub(crate) fn part_at(&self, id: NodeId, screen: Point) -> Option<usize> {
        let last = self.document.node(id)?.kind.texts().len().checked_sub(1)?;
        let page = self.view.to_page(screen);
        let items = self.scene().items.iter().filter(|item| item.node == id);
        // Between two cells, the closer one counts.
        let distance = |item: &SceneItem| {
            let point = item.transform.inverse() * page;
            let area = item.size.to_rect();
            let nearest = Point::new(
                point.x.clamp(area.x0, area.x1),
                point.y.clamp(area.y0, area.y1),
            );
            point.distance(nearest)
        };
        let parts = items.filter(|item| item.part.is_some());
        let hit = parts.min_by(|a, b| distance(a).total_cmp(&distance(b)));
        Some(hit.and_then(|item| item.part).unwrap_or(0).min(last))
    }

    /// While someone types into a table, one click is enough to go to another cell.
    pub(crate) fn click_cell(&mut self, screen: Point) -> bool {
        let typing = self.typing_node();
        let Some(id) = typing.filter(|id| self.table(*id).is_some()) else {
            return false;
        };
        let page = self.view.to_page(screen);
        let is_inside = self.scene().item(id).is_some_and(|item| {
            let point = item.transform.inverse() * page;
            item.size.to_rect().contains(point)
        });
        let Some(part) = self.part_at(id, screen).filter(|_| is_inside) else {
            return false;
        };
        self.type_into_part(id, part, false);
        self.click_text(screen, false);
        true
    }

    fn table(&self, id: NodeId) -> Option<&Table> {
        match &self.document.node(id)?.kind {
            NodeKind::Board(BoardLayer::Table(table)) => Some(table),
            _ => None,
        }
    }

    /// The table after a change around the cell that someone types into, and the cell to
    /// type into then.
    pub(crate) fn edited_table(&self, edit: TableEdit) -> Option<(Table, usize)> {
        let mut table = self.table(self.typing_node()?)?.clone();
        let cell = table.edit(self.typing_part()?, edit)?;
        Some((table, cell))
    }

    pub(crate) fn edit_table(&mut self, edit: TableEdit) {
        let Some(id) = self.typing_node() else {
            return;
        };
        let (Some((new, cell)), Some(node)) = (self.edited_table(edit), self.document.node(id))
        else {
            return;
        };
        // The other columns keep their width.
        let columns = self.table(id).map_or(1, Table::columns);
        let mut size = node.size;
        size.width *= new.columns() as f64 / columns as f64;
        let place = node.transform.to_affine(node.size);
        let props = [
            Prop::Kind(NodeKind::Board(BoardLayer::Table(new))),
            Prop::Size(size),
            Prop::Transform(node.transform.with_affine(place, size)),
        ];
        let ops = props.map(|prop| Op::Set { node: id, prop });
        self.finish_typing();
        self.commit(ops.to_vec());
        self.type_into_part(id, cell, false);
    }

    /// When a shape is removed, its connectors end at the point where it was.
    pub(crate) fn release_connectors(
        &self,
        document: &mut Document,
        ops: &mut Vec<Op>,
    ) -> Result<(), OpError> {
        if !ops.iter().any(|op| matches!(op, Op::Remove { .. })) {
            return Ok(());
        }
        let is_lost = |id| document.node(id).is_none();
        let connectors = document.nodes().filter_map(|(id, _)| {
            let connector = self.document.released(id, is_lost)?;
            let kind = NodeKind::Board(BoardLayer::Connector(connector));
            let prop = Prop::Kind(kind);
            Some(Op::Set { node: id, prop })
        });
        for op in connectors.collect::<Vec<_>>() {
            document.apply(op.clone())?;
            ops.push(op);
        }
        Ok(())
    }

    /// The Tab key while someone types.
    pub fn press_tab(&mut self, backwards: bool) {
        let (Some(node), Some(part)) = (self.typing_node(), self.typing_part()) else {
            return;
        };
        match self.document.node(node).map(|node| &node.kind) {
            Some(NodeKind::Board(BoardLayer::Sticky { .. })) => self.next_note(node),
            Some(NodeKind::Board(BoardLayer::Table(table))) => {
                let last = table.cells().len() - 1;
                match backwards {
                    // The first cell stays.
                    true => self.type_into_part(node, part.saturating_sub(1), false),
                    false if part < last => self.type_into_part(node, part + 1, false),
                    false => {
                        let first = part + 1;
                        self.edit_table(TableEdit::AddRow);
                        self.type_into_part(node, first, false);
                    }
                }
            }
            Some(NodeKind::Board(BoardLayer::Code(_))) => self.insert_text(CODE_TAB),
            _ => self.insert_text("\t"),
        }
    }

    /// Adds an empty note with the same look beside this one, and types into it.
    fn next_note(&mut self, id: NodeId) {
        let Some(node) = self.document.node(id) else {
            return;
        };
        let mut next = node.clone();
        for text in next.kind.texts_mut() {
            text.text.clear();
        }
        if let NodeKind::Board(layer) = &next.kind {
            layer.name().clone_into(&mut next.name);
        }
        let along = Affine::rotate(node.transform.rotation.to_radians());
        let step = along * Vec2::new(node.size.width + NOTE_GAP, 0.0).to_point();
        next.transform.position += step.to_vec2();
        self.finish_typing();
        let id = self.source.reserve_id();
        let Some(index) = self.document.children(next.parent).map(<[_]>::len) else {
            return;
        };
        let parent = next.parent;
        let subtree = Subtree::single(id, next);
        self.commit(vec![Op::Insert {
            subtree,
            parent,
            index,
        }]);
        self.type_into(id, true);
        self.reveal(id);
    }

    /// Moves the page to the left if a new note would be outside of the canvas.
    fn reveal(&mut self, id: NodeId) {
        let Some(item) = self.scene().item(id) else {
            return;
        };
        let bounds = self.view.to_affine().transform_rect_bbox(item.bounds());
        let missing = self.canvas_size().width - NOTE_GAP - bounds.x1;
        if missing < 0.0 {
            self.view = self.view.pan_by(Vec2::new(missing, 0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Modifiers;
    use crate::PastePlace;
    use crate::gesture::tests::drag;
    use draftnook_doc::{Anchor, Document, Side};

    #[test]
    fn tools_follow_from_the_kind_of_document() {
        let mut board = Editor::new(Document::of_kind(DocumentKind::Board));
        board.run(Command::FrameTool);
        assert_eq!(board.tool, Tool::Move);
        board.run(Command::SectionTool);
        assert_eq!(board.tool, Tool::Section);
    }

    fn board() -> Editor {
        let mut board = Editor::new(Document::of_kind(DocumentKind::Board));
        board.set_canvas_size(Size::new(1000.0, 800.0));
        board
    }

    fn click(board: &mut Editor, at: (f64, f64)) {
        board.pointer_down(at.into(), Modifiers::NONE);
        board.pointer_up();
    }

    fn texts(board: &Editor) -> Vec<&str> {
        let page = &board.document().pages()[0];
        let texts = page.children.iter().flat_map(|id| {
            let node = board.document().node(*id).unwrap();
            node.kind.texts()
        });
        texts.map(|content| &content.text[..]).collect()
    }

    #[test]
    fn tab_adds_the_next_note_beside_this_one() {
        let mut board = board();
        board.run(Command::StickyTool);
        click(&mut board, (300.0, 300.0));
        assert!(board.is_typing());
        board.insert_text("One");
        board.press_tab(false);
        board.insert_text("Two");
        board.finish_typing();
        assert_eq!(texts(&board), ["One", "Two"]);
        let page = &board.document().pages()[0].children;
        let places: Vec<_> = page
            .iter()
            .map(|id| board.scene().item(*id).unwrap().bounds())
            .collect();
        assert_eq!(places[0], Rect::new(220.0, 220.0, 380.0, 380.0));
        assert_eq!(places[1], Rect::new(396.0, 220.0, 556.0, 380.0));
        // Everything about the second note is one step.
        board.run(Command::Undo);
        assert_eq!(texts(&board), ["One"]);
    }

    #[test]
    fn an_empty_note_stays_and_a_click_selects_all_of_it() {
        let mut board = board();
        board.run(Command::StickyTool);
        click(&mut board, (300.0, 300.0));
        click(&mut board, (700.0, 700.0));
        assert_eq!(texts(&board), [""]);
        assert!(board.selection().is_empty());
        click(&mut board, (300.0, 300.0));
        assert_eq!(board.selection().len(), 1);
        board.double_click(Point::new(300.0, 300.0));
        assert!(board.is_typing());
    }

    #[test]
    fn a_section_takes_its_notes_along() {
        let mut board = board();
        board.snaps_to_pixels = false;
        board.run(Command::SectionTool);
        drag(&mut board, (100.0, 100.0), (600.0, 500.0), Modifiers::NONE);
        let section = board.selection()[0];
        board.run(Command::StickyTool);
        click(&mut board, (800.0, 300.0));
        board.finish_typing();
        let note = board.selection()[0];
        let parent = |board: &Editor| board.document().node(note).unwrap().parent;
        let center = |board: &Editor| board.scene().item(note).unwrap().bounds().center();

        drag(&mut board, (800.0, 300.0), (300.0, 300.0), Modifiers::NONE);
        assert_eq!(parent(&board), Parent::Node(section));
        let before = center(&board);
        board.pick_up(section, (110.0, 480.0).into(), Modifiers::NONE);
        board.pointer_move((110.0, 580.0).into(), Modifiers::NONE);
        board.pointer_up();
        assert_eq!(center(&board), before + Vec2::new(0.0, 100.0));

        drag(&mut board, (300.0, 400.0), (850.0, 200.0), Modifiers::NONE);
        assert_eq!(parent(&board), Parent::Page(board.page()));
    }

    /// Two rectangles beside each other, with a connector between them.
    fn connected() -> (Editor, [NodeId; 3]) {
        let mut board = board();
        let mut add = |x| {
            board.run(Command::RectangleTool);
            click(&mut board, (x, 200.0));
            board.selection()[0]
        };
        let shapes = [add(200.0), add(600.0)];
        board.run(Command::ConnectorTool);
        drag(&mut board, (260.0, 205.0), (545.0, 195.0), Modifiers::NONE);
        let line = board.selection()[0];
        (board, [shapes[0], shapes[1], line])
    }

    fn ends(board: &Editor, line: NodeId) -> [Point; 2] {
        let route = board.document().route(line).unwrap();
        [route[0], route[route.len() - 1]]
    }

    #[test]
    fn a_connector_follows_its_shapes() {
        let (mut board, [_, second, line]) = connected();
        let points = |x: f64, y: f64| [Point::new(270.0, 200.0), Point::new(x, y)];
        assert_eq!(ends(&board, line), points(530.0, 200.0));
        drag(&mut board, (600.0, 200.0), (640.0, 500.0), Modifiers::NONE);
        assert_eq!(ends(&board, line), points(570.0, 500.0));

        board.selection = vec![second];
        board.run(Command::Delete);
        assert_eq!(ends(&board, line), points(570.0, 500.0));
        let anchors = board
            .document()
            .node(line)
            .unwrap()
            .connector()
            .unwrap()
            .ends;
        assert_eq!(anchors[1], Anchor::Point((570.0, 500.0).into()));
        board.run(Command::Undo);
        assert_eq!(ends(&board, line), points(570.0, 500.0));
        assert!(board.document().node(second).is_some());
    }

    #[test]
    fn copies_are_connected_with_each_other() {
        let (mut board, all) = connected();
        board.selection = all.to_vec();
        board.run(Command::Duplicate);
        let copies = board.selection().to_vec();
        let copy = board.document().node(copies[2]).unwrap();
        let expected = [(copies[0], Side::Right), (copies[1], Side::Left)];
        let expected = expected.map(|(node, side)| Anchor::Layer { node, side });
        assert_eq!(copy.connector().unwrap().ends, expected);

        // Alone, it stays where it is.
        board.selection = vec![all[2]];
        let text = board.copy().unwrap();
        let mut other = self::board();
        other.paste(&text, PastePlace::Same);
        let line = other.selection()[0];
        assert_eq!(ends(&other, line), ends(&board, all[2]));
    }

    #[test]
    fn an_end_can_be_moved() {
        let (mut board, [first, _, line]) = connected();
        drag(&mut board, (530.0, 200.0), (400.0, 400.0), Modifiers::NONE);
        assert_eq!(ends(&board, line)[1], Point::new(400.0, 400.0));
        assert_eq!(board.selection(), [line]);
        drag(&mut board, (400.0, 400.0), (200.0, 235.0), Modifiers::NONE);
        let connector = board.document().node(line).unwrap().connector().unwrap();
        let side = Side::Bottom;
        assert_eq!(connector.ends[1], Anchor::Layer { node: first, side });
    }

    #[test]
    fn a_table_is_filled_with_the_keyboard() {
        let mut board = board();
        board.run(Command::TableTool);
        click(&mut board, (500.0, 300.0));
        let id = board.selection()[0];
        let height = |board: &Editor| board.document().node(id).unwrap().size.height;
        let empty = height(&board);
        for word in ["Name", "Role", "City"] {
            board.insert_text(word);
            board.press_tab(false);
        }
        board.insert_text("A name that needs more than one line in this column");
        // A row is as high as its longest text.
        assert!(height(&board) > empty + 20.0);
        board.press_tab(true);
        board.insert_text(" and country");
        let cells = |board: &Editor| board.table(id).unwrap().cells().len();
        for _ in 2..9 {
            board.press_tab(false);
        }
        assert_eq!(cells(&board), 12);
        board.insert_text("last");
        let words = texts(&board);
        assert_eq!(words[..3], ["Name", "Role", "City and country"]);
        assert_eq!(words[9], "last");

        let width = |board: &Editor| board.document().node(id).unwrap().size.width;
        board.run(Command::RemoveColumn);
        assert_eq!((cells(&board), width(&board)), (8, 320.0));
        assert!(board.is_typing());
        assert!(!board.is_enabled(Command::MoveColumnLeft));
        board.finish_typing();
        assert!(!board.is_enabled(Command::AddRow));
    }

    #[test]
    fn code_grows_with_its_text() {
        let mut board = board();
        board.run(Command::CodeTool);
        click(&mut board, (500.0, 300.0));
        let id = board.selection()[0];
        let size = |board: &Editor| board.document().node(id).unwrap().size;
        let before = size(&board);
        board.insert_text("if (a) {\n");
        board.press_tab(false);
        board.insert_text(&format!("return \"{}\";", "long ".repeat(20)));
        assert!(texts(&board)[0].contains("\n    return"));
        let after = size(&board);
        assert!(after.width > before.width && after.height > before.height);
        // One layer of text for each color.
        let parts = board.scene().items.iter().filter(|item| item.node == id);
        assert_eq!(parts.filter(|item| item.part.is_some()).count(), 3);
    }

    #[test]
    fn a_flow_of_ten_shapes_stays_connected() {
        let mut board = board();
        let place = |index: usize| {
            let (column, row) = (index % 5, index / 5);
            Point::new(100.0 + 220.0 * column as f64, 150.0 + 300.0 * row as f64)
        };
        let mut shapes = vec![];
        for index in 0..10 {
            board.run(Command::RectangleTool);
            click(&mut board, place(index).into());
            shapes.push(board.selection()[0]);
        }
        let mut lines = vec![];
        for index in 0..9 {
            let (from, to) = (place(index), place(index + 1));
            board.run(Command::ConnectorTool);
            let (from, to) = ((from.x + 65.0, from.y), (to.x - 60.0, to.y));
            drag(&mut board, from, to, Modifiers::NONE);
            lines.push(board.selection()[0]);
        }
        let check = |board: &Editor| {
            for (index, line) in lines.iter().enumerate() {
                for (end, shape) in ends(board, *line).into_iter().zip(&shapes[index..]) {
                    let item = board.scene().item(*shape).unwrap();
                    let area = item.transform.transform_rect_bbox(item.size.to_rect());
                    let is_outside = area.inflate(0.1, 0.1).contains(end);
                    let is_inside = area.inflate(-0.1, -0.1).contains(end);
                    assert!(is_outside && !is_inside, "{index}: {end:?} {area:?}");
                }
            }
        };
        check(&board);
        for (index, shape) in shapes.iter().enumerate() {
            board.selection = vec![*shape];
            let from = place(index);
            let to = from + Vec2::new(30.0 * index as f64 - 90.0, 25.0 * index as f64 + 20.0);
            drag(&mut board, from.into(), to.into(), Modifiers::NONE);
            check(&board);
        }
        for _ in &shapes {
            board.run(Command::Undo);
            check(&board);
        }
    }
}
