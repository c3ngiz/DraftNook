//! What the layers of a whiteboard look like. Each of them is one item for its shape and
//! one for every text in it, so drawing and export know nothing about them.

use draftnook_doc::kurbo::{Rect, Size};
use draftnook_doc::{BoardLayer, Color, Fill, Node, NodeKind, TextContent, TextSizing};
use draftnook_text::Fonts;

/// The room between the edge of a note and its text.
const NOTE_PADDING: f64 = 16.0;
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

pub(crate) fn parts(node: &Node, fonts: &Fonts) -> Vec<Part> {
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
    }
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

    fn note(text: &str) -> (Size, f64) {
        let fonts = Fonts::new();
        let mut layer = BoardLayer::sticky(false);
        let BoardLayer::Sticky { text: content, .. } = &mut layer;
        content.text = text.to_owned();
        let size = board_size(&fonts, Size::new(160.0, 160.0), &layer);
        let rect = size.to_rect();
        let page = draftnook_doc::Document::new().add_page("Page 1");
        let parent = draftnook_doc::Parent::Page(page);
        let node = Node::new(parent, "Note", rect, NodeKind::Board(layer));
        (size, parts(&node, &fonts)[0].content.size)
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
}
