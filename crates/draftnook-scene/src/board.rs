//! What the layers of a whiteboard look like. Each of them is one item for its shape and
//! one for every text in it, so drawing and export know nothing about them.

use std::f64::consts::FRAC_1_SQRT_2;

use draftnook_doc::kurbo::{self, BezPath, Ellipse, ParamCurve, Point, Rect, Shape, Size};
use draftnook_doc::{
    BoardLayer, BoardShape, Color, Document, Fill, LineEnd, Node, NodeId, NodeKind, TextContent,
    TextSizing,
};
use draftnook_text::Fonts;

use crate::{TOLERANCE, widest};

/// The room between the edge of a note and its text.
const NOTE_PADDING: f64 = 16.0;
/// The same for a shape.
const SHAPE_PADDING: f64 = 8.0;
/// How round the corners of a rounded rectangle are.
const SHAPE_RADIUS: f64 = 16.0;
/// How round the corners of a connector are.
const CORNER_RADIUS: f64 = 8.0;
/// Between a connector and its text.
const LABEL_GAP: f64 = 6.0;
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
}

/// What is drawn for a connector.
pub(crate) struct Line {
    pub path: BezPath,
    /// Around its text.
    pub label: Rect,
}

/// `node` is the measured layer, and the result is in its coordinates.
pub(crate) fn line(document: &Document, id: NodeId, node: &Node, fonts: &Fonts) -> Option<Line> {
    let connector = node.connector()?;
    let saved = document.node(id)?.transform.to_affine(Size::ZERO);
    let to_box = node.transform.to_affine(node.size).inverse() * saved;
    let points: Vec<_> = document
        .route(id)?
        .into_iter()
        .map(|p| to_box * p)
        .collect();
    let segments = points
        .windows(2)
        .map(|ends| kurbo::Line::new(ends[0], ends[1]));
    let segments: Vec<_> = segments.collect();
    let longest = segments
        .iter()
        .max_by(|a, b| a.length().total_cmp(&b.length()));
    let size = fonts.layout(&connector.text, Size::ZERO).size;
    let label = Rect::from_center_size(longest?.midpoint(), size);
    let gap = match connector.text.text.is_empty() {
        true => Rect::ZERO,
        false => label.inflate(LABEL_GAP, 0.0),
    };
    let mut path = BezPath::new();
    path.move_to(segments.first()?.p0);
    for (index, segment) in segments.iter().enumerate() {
        // Every corner takes a part of the lines at both of its sides.
        let rounded = |other: Option<&kurbo::Line>| {
            other.map_or(0.0, |other| {
                let shorter = segment.length().min(other.length());
                CORNER_RADIUS.min(shorter / 2.0) / segment.length()
            })
        };
        let next = segments.get(index + 1);
        let before = index.checked_sub(1).and_then(|index| segments.get(index));
        let straight = segment.subsegment(rounded(before)..1.0 - rounded(next));
        for (from, to) in outside(straight, gap) {
            if from > 0.0 {
                path.move_to(straight.eval(from));
            }
            path.line_to(straight.eval(to));
        }
        if let Some(next) = next {
            // The text can hide the end of this line.
            path.move_to(straight.p1);
            let radius = CORNER_RADIUS.min(segment.length().min(next.length()) / 2.0);
            path.quad_to(segment.p1, next.eval(radius / next.length()));
        }
    }
    let head = 4.0 * widest(&node.strokes);
    let ends = [segments.first()?.reversed(), *segments.last()?];
    for (cap, line) in connector.caps.iter().zip(ends) {
        let length = line.length();
        if *cap == LineEnd::Arrow && length > 0.0 {
            let back = (line.p0 - line.p1) / length * head;
            path.move_to(line.p1 + back + back.turn_90());
            path.line_to(line.p1);
            path.line_to(line.p1 + back - back.turn_90());
        }
    }
    Some(Line { path, label })
}

/// The parts of a line that do not cross the area, from 0 to 1.
fn outside(line: kurbo::Line, area: Rect) -> Vec<(f64, f64)> {
    let mut inside = (0.0_f64, 1.0_f64);
    let direction = line.p1 - line.p0;
    for (start, direction, min, max) in [
        (line.p0.x, direction.x, area.x0, area.x1),
        (line.p0.y, direction.y, area.y0, area.y1),
    ] {
        if direction != 0.0 {
            let (a, b) = ((min - start) / direction, (max - start) / direction);
            inside = (inside.0.max(a.min(b)), inside.1.min(a.max(b)));
        } else if !(min..=max).contains(&start) {
            return vec![(0.0, 1.0)];
        }
    }
    if inside.0 >= inside.1 {
        return vec![(0.0, 1.0)];
    }
    let rest = [(0.0, inside.0), (inside.1, 1.0)].into_iter();
    rest.filter(|(from, to)| from < to).collect()
}

/// `label` is the place for the text of a connector.
pub(crate) fn parts(node: &Node, label: Option<Rect>, fonts: &Fonts) -> Vec<Part> {
    let NodeKind::Board(layer) = &node.kind else {
        return vec![];
    };
    match layer {
        BoardLayer::Sticky { text, .. } => {
            let area = node.size.to_rect().inset(-NOTE_PADDING);
            vec![Part {
                index: 0,
                area,
                content: shrunk(fonts, text, area.size()),
                fills: vec![Fill::solid(ink_on(&node.fills))],
            }]
        }
        BoardLayer::Shape { shape, text } => vec![Part {
            index: 0,
            area: text_area(*shape, node.size).inset(-SHAPE_PADDING),
            content: text.clone(),
            fills: vec![Fill::solid(ink_on(&node.fills))],
        }],
        BoardLayer::Connector(connector) => vec![Part {
            index: 0,
            area: label.unwrap_or_default(),
            content: connector.text.clone(),
            fills: vec![Fill::solid(DARK_INK)],
        }],
    }
}

/// The outline in the coordinates of the layer.
pub(crate) fn path(layer: &BoardLayer, size: Size) -> BezPath {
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
    match layer {
        BoardLayer::Shape { shape, .. } => match shape {
            BoardShape::Rectangle => rect.to_path(TOLERANCE),
            BoardShape::Rounded => {
                let radius = SHAPE_RADIUS.min(rect.width().min(rect.height()) / 2.0);
                rect.to_rounded_rect(radius).to_path(TOLERANCE)
            }
            BoardShape::Ellipse => Ellipse::from_rect(rect).to_path(TOLERANCE),
            BoardShape::Diamond => points(&[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]),
            BoardShape::Triangle => points(&[(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)]),
        },
        BoardLayer::Sticky { .. } => rect.to_path(TOLERANCE),
        // See `line`.
        BoardLayer::Connector(_) => BezPath::new(),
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
        let page = draftnook_doc::Document::new().add_page("Page 1");
        let parent = draftnook_doc::Parent::Page(page);
        let node = Node::new(parent, "Note", rect, NodeKind::Board(layer));
        (size, parts(&node, None, &fonts)[0].content.size)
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
            let path = path(&layer, size);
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
