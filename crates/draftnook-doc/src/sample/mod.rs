//! Pages with made-up content for the app, tests and the benchmark.

pub(crate) mod home_screen;

use kurbo::{Point, Rect, Size};

use crate::{Color, Document, Node, Parent};

const CARD: Size = Size::new(240.0, 200.0);
const GAP: f64 = 40.0;

/// The parts of a card: name, left, top, width, height.
const PARTS: [(&str, f64, f64, f64, f64); 5] = [
    ("Card", 0.0, 0.0, 240.0, 200.0),
    ("Picture", 12.0, 12.0, 216.0, 96.0),
    ("Title", 12.0, 122.0, 140.0, 12.0),
    ("Text", 12.0, 144.0, 200.0, 8.0),
    ("Button", 12.0, 164.0, 72.0, 24.0),
];

/// One page with exactly `layers` rectangles, arranged as a square grid of cards.
pub fn cards(layers: usize) -> Document {
    let accents = [0xB45309, 0x0F766E, 0x7C3AED, 0xBE123C].map(Color::hex);
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    let columns = (layers.div_ceil(PARTS.len()) as f64).sqrt().ceil() as usize;

    for index in 0..layers {
        let card = index / PARTS.len();
        let (name, left, top, width, height) = PARTS[index % PARTS.len()];
        let accent = accents[card % accents.len()];
        let color = match name {
            "Card" => Color::hex(0xFFFFFF),
            "Picture" => accent.with_alpha(0.35),
            "Title" => Color::hex(0x1B1A18),
            "Text" => Color::hex(0xA8A49C),
            _ => accent,
        };
        let origin = Point::new(
            (card % columns) as f64 * (CARD.width + GAP) + left,
            (card / columns) as f64 * (CARD.height + GAP) + top,
        );
        let rect = Rect::from_origin_size(origin, (width, height));
        document.add_node(Node::rectangle(Parent::Page(page), name, rect, color));
    }
    document
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_exactly_the_requested_layers() {
        for count in [0, 1, 1000] {
            assert_eq!(cards(count).pages()[0].children.len(), count);
        }
    }
}
