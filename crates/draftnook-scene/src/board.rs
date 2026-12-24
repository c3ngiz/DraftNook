//! What the layers of a whiteboard look like. Each of them is one item for its shape and
//! one for every text in it, so drawing and export know nothing about them.

use std::f64::consts::FRAC_1_SQRT_2;
use std::ops::Range;

use draftnook_doc::kurbo::{BezPath, Ellipse, Point, Rect, Shape, Size, Vec2};
use draftnook_doc::{
    BoardLayer, BoardShape, Color, Document, Fill, Node, NodeId, NodeKind, TextContent, TextSizing,
};
use draftnook_text::Fonts;

use crate::code::{self, Token};
use crate::{TOLERANCE, connector, table};

/// The room between the edge of a note and its text.
const NOTE_PADDING: f64 = 16.0;
/// The same for a shape.
const SHAPE_PADDING: f64 = 8.0;
/// The same for code.
const CODE_PADDING: f64 = 16.0;
/// How round the corners of a rounded rectangle are.
const SHAPE_RADIUS: f64 = 16.0;
/// How much the text of a note shrinks in one step.
const SHRINK: f64 = 2.0;
const DARK_INK: Color = Color::hex(0x1B1A18);
const LIGHT_INK: Color = Color::hex(0xFFFFFF);

/// A text inside a layer.
pub(crate) struct Part {
    /// Where it stands in `NodeKind::texts`.
    pub index: usize,
    /// In the layer.
    pub area: Rect,
    pub content: TextContent,
    pub fills: Vec<Fill>,
    /// Only these characters. `None` shows all.
    pub only: Option<Vec<Range<usize>>>,
}

/// How a layer looks.
pub(crate) struct Look {
    pub path: BezPath,
    pub parts: Vec<Part>,
}

/// `node` is the measured layer, and the result is in its coordinates. `None` for layers
/// that are not only for boards.
pub(crate) fn look(document: &Document, id: NodeId, node: &Node, fonts: &Fonts) -> Option<Look> {
    let NodeKind::Board(layer) = &node.kind else {
        return None;
    };
    let ink = ink_on(&node.fills);
    let part = |index, area, content, ink| Part {
        index,
        area,
        content,
        fills: vec![Fill::solid(ink)],
        only: None,
    };
    Some(match layer {
        BoardLayer::Sticky { text, .. } => {
            let area = node.size.to_rect().inset(-NOTE_PADDING);
            let content = shrunk(fonts, text, area.size());
            Look {
                path: node.size.to_rect().to_path(TOLERANCE),
                parts: vec![part(0, area, content, ink)],
            }
        }
        BoardLayer::Shape { shape, text } => {
            let area = text_area(*shape, node.size).inset(-SHAPE_PADDING);
            Look {
                path: outline(*shape, node.size),
                parts: vec![part(0, area, text.clone(), ink)],
            }
        }
        BoardLayer::Connector(connector) => {
            let line = connector::line(document, id, node, fonts)?;
            let text = connector.text.clone();
            Look {
                path: line.path,
                // The line has no fill, so this stands on whatever is behind it.
                parts: vec![part(0, line.label, text, DARK_INK)],
            }
        }
        BoardLayer::Table(table) => {
            let heights = table::row_heights(table, node.size.width, fonts);
            let areas = table::cells(table, node.size.width, &heights).into_iter();
            let cells = areas.zip(table.cells()).enumerate();
            let parts = cells.map(|(index, (area, cell))| part(index, area, cell.clone(), ink));
            Look {
                path: table::path(table, node.size, &heights),
                parts: parts.collect(),
            }
        }
        BoardLayer::Code(code) => {
            let area = node.size.to_rect().inset(-CODE_PADDING);
            let tokens = code::tokens(code.language, &code.text.text);
            // One part for each color. They lie on top of each other.
            let colored = Token::ALL.map(|token| {
                let ranges = tokens.iter().filter(|(_, other)| *other == token);
                let ranges: Vec<_> = ranges.map(|(range, _)| range.clone()).collect();
                (token.color(ink == LIGHT_INK), ranges)
            });
            let length = code.text.text.len();
            let colored = colored.into_iter().filter(|(_, ranges)| !ranges.is_empty());
            // The first one is needed for the caret, even if it is empty.
            let parts = [(ink, between(&tokens, length))].into_iter().chain(colored);
            let parts = parts.map(|(color, ranges)| Part {
                only: Some(ranges),
                ..part(0, area, code.text.clone(), color)
            });
            Look {
                path: node.size.to_rect().to_path(TOLERANCE),
                parts: parts.collect(),
            }
        }
    })
}

/// What lies between the tokens.
fn between(tokens: &[(Range<usize>, Token)], length: usize) -> Vec<Range<usize>> {
    let starts = [0]
        .into_iter()
        .chain(tokens.iter().map(|(token, _)| token.end));
    let ends = tokens.iter().map(|(token, _)| token.start).chain([length]);
    let rest = starts.zip(ends).map(|(start, end)| start..end);
    rest.filter(|range| !range.is_empty()).collect()
}

fn outline(shape: BoardShape, size: Size) -> BezPath {
    let rect = size.to_rect();
    let points = |points: &[(f64, f64)]| {
        let mut path = BezPath::new();
        for (index, (x, y)) in points.iter().enumerate() {
            let point = Point::new(x * size.width, y * size.height);
            match index {
                0 => path.move_to(point),
                _ => path.line_to(point),
            }
        }
        path.close_path();
        path
    };
    match shape {
        BoardShape::Rectangle => rect.to_path(TOLERANCE),
        BoardShape::Rounded => {
            let radius = SHAPE_RADIUS.min(rect.width().min(rect.height()) / 2.0);
            rect.to_rounded_rect(radius).to_path(TOLERANCE)
        }
        BoardShape::Ellipse => Ellipse::from_rect(rect).to_path(TOLERANCE),
        BoardShape::Diamond => points(&[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]),
        BoardShape::Triangle => points(&[(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)]),
    }
}

/// The largest upright rectangle inside of a shape.
fn text_area(shape: BoardShape, size: Size) -> Rect {
    let part = match shape {
        BoardShape::Rectangle | BoardShape::Rounded => Rect::new(0.0, 0.0, 1.0, 1.0),
        BoardShape::Ellipse => {
            let edge = (1.0 - FRAC_1_SQRT_2) / 2.0;
            Rect::new(edge, edge, 1.0 - edge, 1.0 - edge)
        }
        BoardShape::Diamond => Rect::new(0.25, 0.25, 0.75, 0.75),
        BoardShape::Triangle => Rect::new(0.25, 0.5, 0.75, 1.0),
    };
    Rect::new(
        part.x0 * size.width,
        part.y0 * size.height,
        part.x1 * size.width,
        part.y1 * size.height,
    )
}

/// The size that a layer of a board gets from its content.
pub fn board_size(fonts: &Fonts, size: Size, layer: &BoardLayer) -> Size {
    match layer {
        BoardLayer::Sticky { wide, text } => {
            let height = if *wide { size.width / 2.0 } else { size.width };
            let room = Size::new(size.width, height).to_rect().inset(-NOTE_PADDING);
            let content = shrunk(fonts, text, room.size());
            let needed = fonts.layout(&content, room.size()).size.height + 2.0 * NOTE_PADDING;
            Size::new(size.width, height.max(needed.ceil()))
        }
        BoardLayer::Shape { shape, text } => {
            let room = text_area(*shape, size).inset(-SHAPE_PADDING).size();
            let needed = fonts.layout(text, room).size.height + 2.0 * SHAPE_PADDING;
            let part = text_area(*shape, Size::new(1.0, 1.0)).height();
            Size::new(size.width, size.height.max((needed / part).ceil()))
        }
        BoardLayer::Connector(_) => size,
        BoardLayer::Table(table) => {
            let heights = table::row_heights(table, size.width, fonts);
            Size::new(size.width, heights.iter().sum())
        }
        BoardLayer::Code(code) => {
            let needed = fonts.layout(&code.text, Size::ZERO).size;
            let needed = needed.to_vec2().ceil() + 2.0 * Vec2::splat(CODE_PADDING);
            Size::new(size.width.max(needed.x), needed.y)
        }
    }
}

/// The largest text that fits, but never smaller than the limit.
fn shrunk(fonts: &Fonts, text: &TextContent, room: Size) -> TextContent {
    let mut content = text.clone();
    let words = TextContent {
        text: text.text.split_whitespace().collect::<Vec<_>>().join("\n"),
        sizing: TextSizing::AutoWidth,
        ..text.clone()
    };
    while content.size > BoardLayer::SMALLEST_TEXT {
        // A long word would break in the middle, which is hard to read.
        let words = TextContent {
            size: content.size,
            ..words.clone()
        };
        if fonts.layout(&content, room).size.height <= room.height
            && fonts.layout(&words, room).size.width <= room.width
        {
            break;
        }
        content.size = (content.size - SHRINK).max(BoardLayer::SMALLEST_TEXT);
    }
    content
}

/// Dark on light colors, and light on dark ones.
fn ink_on(fills: &[Fill]) -> Color {
    let front = fills.iter().rev().filter(|fill| fill.visible);
    let color = front.filter_map(Fill::color).next();
    // With a transparent color, the light page shines through.
    let color = color.filter(|color| color.alpha > 0.5);
    let brightness = color.map_or(1.0, |color| {
        0.3 * color.red + 0.6 * color.green + 0.1 * color.blue
    });
    if brightness > 0.5 {
        DARK_INK
    } else {
        LIGHT_INK
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{DocumentKind, Parent};

    fn with_text(layer: BoardLayer, text: &str) -> BoardLayer {
        let mut kind = NodeKind::Board(layer);
        text.clone_into(&mut kind.texts_mut()[0].text);
        match kind {
            NodeKind::Board(layer) => layer,
            _ => unreachable!(),
        }
    }

    fn note(text: &str) -> (Size, f64) {
        let fonts = Fonts::new();
        let layer = with_text(BoardLayer::sticky(false), text);
        let size = board_size(&fonts, Size::new(160.0, 160.0), &layer);
        let rect = size.to_rect();
        let mut document = Document::of_kind(DocumentKind::Board);
        let parent = Parent::Page(document.add_page("Page 1"));
        let node = Node::new(parent, "Note", rect, NodeKind::Board(layer));
        let id = document.add_node(node.clone()).unwrap();
        (
            size,
            look(&document, id, &node, &fonts).unwrap().parts[0]
                .content
                .size,
        )
    }

    #[test]
    fn a_text_shrinks_first_and_then_the_note_grows() {
        assert_eq!(note("Short"), (Size::new(160.0, 160.0), 24.0));
        let (size, text) = note("A few more words that need some room");
        assert_eq!(size.height, 160.0);
        assert!(text < 24.0 && text > BoardLayer::SMALLEST_TEXT);
        let (size, text) = note(&"Many words. ".repeat(60));
        assert!(size.height > 160.0);
        assert_eq!(text, BoardLayer::SMALLEST_TEXT);
    }

    #[test]
    fn a_long_word_shrinks_before_it_breaks() {
        assert!(note("Extraordinary").1 < 24.0);
    }

    #[test]
    fn a_text_stays_inside_of_its_shape() {
        let fonts = Fonts::new();
        for shape in [
            BoardShape::Rectangle,
            BoardShape::Rounded,
            BoardShape::Ellipse,
            BoardShape::Diamond,
            BoardShape::Triangle,
        ] {
            let text = "Is there anything else that somebody has to decide?";
            let layer = with_text(BoardLayer::shape(shape), text);
            let size = board_size(&fonts, Size::new(140.0, 80.0), &layer);
            assert_eq!(board_size(&fonts, size, &layer), size);
            let area = text_area(shape, size).inset(-SHAPE_PADDING);
            let BoardLayer::Shape { text, .. } = &layer else {
                continue;
            };
            let text = fonts.layout(text, area.size()).bounds + area.origin().to_vec2();
            let path = outline(shape, size);
            for corner in [
                (text.x0, text.y0),
                (text.x1, text.y0),
                (text.x1, text.y1),
                (text.x0, text.y1),
            ] {
                assert!(path.contains(corner.into()), "{shape:?} {corner:?}");
            }
        }
    }
}
