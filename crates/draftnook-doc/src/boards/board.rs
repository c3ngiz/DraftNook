//! Whiteboards, and what makes them different from designs.

use std::slice;

use serde::{Deserialize, Serialize};

use crate::{
    CodeBlock, Connector, Document, Node, NodeKind, OpError, Prop, Subtree, Table, TextAlign,
    TextContent, TextSizing, VerticalAlign,
};

/// What a document is for. Everything else about it is the same, so all kinds share the
/// canvas, the file format and most of the layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DocumentKind {
    /// Screens and components.
    #[default]
    Design,
    /// A whiteboard for ideas and diagrams.
    Board,
    /// Slides for a presentation.
    Deck,
}

/// A layer that only exists on boards. All of them share one `NodeKind`, so the rest of the
/// program knows only that there are such layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BoardLayer {
    /// A note whose text becomes smaller until it fits. The size of the text is the largest
    /// one. The height of the layer follows from its width and its text.
    Sticky { wide: bool, text: TextContent },
    /// Part of a diagram. It grows when its text needs more room.
    Shape {
        shape: BoardShape,
        text: TextContent,
    },
    /// See `Document::measured` for its place and size.
    Connector(Connector),
    /// Its height follows from the texts.
    Table(Table),
    /// Its size follows from the text.
    Code(CodeBlock),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoardShape {
    Rectangle,
    Rounded,
    Ellipse,
    Diamond,
    /// With the point at the top.
    Triangle,
}

impl BoardLayer {
    /// The smallest text that a note shrinks to. After that, the note grows.
    pub const SMALLEST_TEXT: f64 = 12.0;

    pub fn sticky(wide: bool) -> Self {
        let text = TextContent {
            size: 24.0,
            align: TextAlign::Left,
            sizing: TextSizing::AutoHeight,
            ..TextContent::new("")
        };
        Self::Sticky { wide, text }
    }

    pub fn shape(shape: BoardShape) -> Self {
        let text = TextContent {
            align: TextAlign::Center,
            vertical: VerticalAlign::Middle,
            sizing: TextSizing::Fixed,
            ..TextContent::new("")
        };
        Self::Shape { shape, text }
    }

    /// What a new layer of this kind is called.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Sticky { .. } => "Sticky note",
            Self::Connector(_) => "Connector",
            Self::Table(_) => "Table",
            Self::Code(_) => "Code",
            Self::Shape { shape, .. } => match shape {
                BoardShape::Rectangle => "Rectangle",
                BoardShape::Rounded => "Rounded rectangle",
                BoardShape::Ellipse => "Ellipse",
                BoardShape::Diamond => "Diamond",
                BoardShape::Triangle => "Triangle",
            },
        }
    }

    pub fn texts(&self) -> &[TextContent] {
        match self {
            Self::Sticky { text, .. } | Self::Shape { text, .. } => slice::from_ref(text),
            Self::Connector(connector) => slice::from_ref(&connector.text),
            Self::Table(table) => table.cells(),
            Self::Code(code) => slice::from_ref(&code.text),
        }
    }

    fn texts_mut(&mut self) -> &mut [TextContent] {
        match self {
            Self::Sticky { text, .. } | Self::Shape { text, .. } => slice::from_mut(text),
            Self::Connector(connector) => slice::from_mut(&mut connector.text),
            Self::Table(table) => table.cells_mut(),
            Self::Code(code) => slice::from_mut(&mut code.text),
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let is_shape_valid = match self {
            Self::Connector(connector) => connector.is_valid(),
            Self::Table(table) => table.is_valid(),
            _ => true,
        };
        is_shape_valid && self.texts().iter().all(TextContent::is_valid)
    }
}

impl NodeKind {
    /// Everything that can be written in this layer. A table has a text for each cell.
    pub fn texts(&self) -> &[TextContent] {
        match self {
            Self::Text(content) => slice::from_ref(content),
            Self::Board(layer) => layer.texts(),
            _ => &[],
        }
    }

    pub fn texts_mut(&mut self) -> &mut [TextContent] {
        match self {
            Self::Text(content) => slice::from_mut(content),
            Self::Board(layer) => layer.texts_mut(),
            _ => &mut [],
        }
    }
}

impl DocumentKind {
    pub(crate) fn is_design(&self) -> bool {
        *self == Self::Design
    }

    /// What this kind of document is called in the app.
    pub fn name(self) -> &'static str {
        match self {
            Self::Design => "design",
            Self::Board => "board",
            Self::Deck => "deck",
        }
    }
}

impl Document {
    /// An empty document of this kind.
    pub fn of_kind(kind: DocumentKind) -> Self {
        let mut document = Self::new();
        document.kind = kind;
        document
    }

    pub fn kind(&self) -> DocumentKind {
        self.kind
    }

    /// Components and prototypes only exist in designs, and notes only on boards.
    pub(crate) fn check_belongs(&self, node: &Node) -> Result<(), OpError> {
        let is_for_design = node.component.is_some()
            || node.component_set.is_some()
            || node.instance().is_some()
            || !node.interactions.is_empty();
        let is_for_board = matches!(node.kind, NodeKind::Board(_));
        self.check_side(is_for_design, is_for_board)
    }

    fn check_side(&self, is_for_design: bool, is_for_board: bool) -> Result<(), OpError> {
        let is_wrong = match self.kind {
            DocumentKind::Design | DocumentKind::Deck => is_for_board,
            DocumentKind::Board => is_for_design,
        };
        match is_wrong {
            true => Err(OpError::WrongDocument),
            false => Ok(()),
        }
    }

    pub(crate) fn check_prop_belongs(&self, prop: &Prop) -> Result<(), OpError> {
        let is_for_design = match prop {
            Prop::Component(new) | Prop::ComponentSet(new) => new.is_some(),
            Prop::Interactions(new) => !new.is_empty(),
            Prop::Kind(NodeKind::Instance(_)) => true,
            _ => false,
        };
        self.check_side(
            is_for_design,
            matches!(prop, Prop::Kind(NodeKind::Board(_))),
        )
    }

    /// Makes copied layers fit into this document. `None` if that is not possible.
    pub fn adapted(&self, mut subtree: Subtree) -> Option<Subtree> {
        if self.kind == DocumentKind::Board {
            for node in subtree.nodes.values_mut() {
                node.component = None;
                node.component_set = None;
                node.interactions.clear();
            }
        }
        let mut nodes = subtree.nodes.values();
        let belongs = nodes.all(|node| self.check_belongs(node).is_ok());
        belongs.then_some(subtree)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Component, Interaction, Op, Parent, Trigger};
    use kurbo::Rect;

    #[test]
    fn a_board_has_no_components_and_no_prototypes() {
        let mut board = Document::of_kind(DocumentKind::Board);
        let page = Parent::Page(board.add_page("Page 1"));
        let frame = Node::frame(page, "Frame", Rect::new(0.0, 0.0, 10.0, 10.0));
        let node = board.add_node(frame.clone()).unwrap();
        for prop in [
            Prop::Component(Some(Component::default())),
            Prop::Interactions(vec![Interaction {
                trigger: Trigger::Click,
                actions: vec![],
            }]),
        ] {
            let refused = board.apply(Op::Set { node, prop });
            assert_eq!(refused, Err(OpError::WrongDocument));
        }
        let component = Node {
            component: Some(Component::default()),
            ..frame
        };
        assert_eq!(board.add_node(component.clone()), None);
        let id = board.reserve_id();
        let copy = board.adapted(Subtree::single(id, component)).unwrap();
        assert_eq!(copy.nodes[&id].component, None);
    }

    #[test]
    fn a_design_has_no_notes() {
        let mut design = Document::new();
        let page = Parent::Page(design.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let kind = NodeKind::Board(BoardLayer::sticky(false));
        let note = Node::new(page, "Note", rect, kind);
        assert_eq!(design.add_node(note.clone()), None);
        let id = design.reserve_id();
        assert!(design.adapted(Subtree::single(id, note)).is_none());
    }
}
