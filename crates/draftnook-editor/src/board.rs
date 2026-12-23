//! What is different on a whiteboard.

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{
    BoardLayer, BoardShape, Color, DocumentKind, Node, NodeId, NodeKind, Op, Parent, Stroke,
    Subtree,
};

use crate::gesture::{INK, Tool};
use crate::{Command, Editor};

/// The width of a new note.
const NOTE_SIZE: f64 = 160.0;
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
    /// Whether it exists in this kind of document. Menus leave out all others.
    pub fn works_on(self, kind: DocumentKind) -> bool {
        let is_for_design = matches!(
            self,
            Self::Variables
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
            Self::StickyTool | Self::RoundedTool | Self::DiamondTool
        );
        match kind {
            DocumentKind::Design => !is_for_board,
            DocumentKind::Board => !is_for_design,
        }
    }
}

/// The size of what a click with this tool creates on a board.
pub(crate) fn click_size(tool: Tool) -> Option<Size> {
    match tool {
        Tool::Sticky => Some(Size::new(NOTE_SIZE, NOTE_SIZE)),
        Tool::Rectangle | Tool::Rounded => Some(Size::new(140.0, 80.0)),
        Tool::Ellipse | Tool::Diamond | Tool::Polygon => Some(Size::new(160.0, 120.0)),
        _ => None,
    }
}

/// What this tool draws on a board. `None` if it is the same as in a design.
pub(crate) fn board_layer(tool: Tool, parent: Parent, area: Rect) -> Option<Node> {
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
        let mut items = self.scene().items.iter().filter(|item| item.node == id);
        let hit = items.find(|item| {
            let point = item.transform.inverse() * page;
            item.part.is_some() && item.size.to_rect().contains(point)
        });
        Some(hit.and_then(|item| item.part).unwrap_or(0).min(last))
    }

    /// The Tab key while someone types.
    pub fn press_tab(&mut self, _backwards: bool) {
        let Some(node) = self.typing_node() else {
            return;
        };
        match self.document.node(node).map(|node| &node.kind) {
            Some(NodeKind::Board(BoardLayer::Sticky { .. })) => self.next_note(node),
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
    use crate::gesture::tests::drag;
    use draftnook_doc::Document;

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
}
