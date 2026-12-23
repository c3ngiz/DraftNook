//! Whether texts can be read, following WCAG 2.2.
//!
//! The colors come from the finished picture. So gradients, photos, opacity and layers in
//! between count exactly as somebody sees them.

use draftnook_doc::kurbo::Affine;
use draftnook_doc::{Color, Fill, NodeId};
use draftnook_scene::{Scene, SceneItem};
use tiny_skia::{Pixmap, PremultipliedColorU8};

use crate::render_page;

/// Small letters have more pixels without a soft edge when they are drawn larger.
const SCALE: f64 = 2.0;
/// The longest side of a picture, for very large texts.
const MAX_SIDE: f64 = 1000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextContrast {
    pub node: NodeId,
    /// At the weakest place, from 1 to 21.
    pub ratio: f32,
}

/// The contrast of every text that somebody can see.
pub fn text_contrasts(scene: &Scene) -> Vec<TextContrast> {
    let mut scene = scene.clone();
    let mut found = vec![];
    for index in 0..scene.items.len() {
        if scene.items[index].text.is_none() {
            continue;
        }
        if let Some(ratio) = weakest(&mut scene, index) {
            let node = scene.items[index].node;
            found.push(TextContrast { node, ratio });
        }
    }
    found
}

/// What a text of this size needs at least. Large text is easier to read.
pub fn needed_contrast(size: f64, weight: u16) -> f32 {
    // WCAG says 18 points, or 14 points in bold. A point is 4/3 of a pixel.
    let is_large = size >= 24.0 || (size >= 56.0 / 3.0 && weight >= 700);
    if is_large { 3.0 } else { 4.5 }
}

fn weakest(scene: &mut Scene, index: usize) -> Option<f32> {
    let area = scene.items[index].extent;
    let scale = SCALE.min(MAX_SIDE / area.width().max(area.height()));
    let view = Affine::scale(scale) * Affine::translate(-area.origin().to_vec2());
    let [width, height] = [area.width(), area.height()].map(|side| (side * scale).ceil() as u32);
    let original = scene.items[index].clone();
    let mut draw = |fills: Vec<Fill>| {
        scene.items[index] = SceneItem {
            fills,
            strokes: vec![],
            effects: vec![],
            ..original.clone()
        };
        let picture = render_page(scene, view, width, height);
        scene.items[index] = original.clone();
        picture
    };
    let text = draw(original.fills.clone())?;
    let behind = draw(vec![])?;
    // Where black and white letters look different, nothing covers them. The difference is
    // the largest inside of a letter, and smaller at its soft edge.
    let black = draw(vec![Fill::solid(Color::hex(0x000000))])?;
    let white = draw(vec![Fill::solid(Color::hex(0xFFFFFF))])?;
    let visible = differences(&black, &white);
    let most = visible.iter().copied().max().filter(|most| *most > 0)?;
    // Rounding can make a difference of one or two.
    let inside = visible.iter().map(|part| part.saturating_add(2) >= most);
    let pixels = text.pixels().iter().zip(behind.pixels()).zip(inside);
    let ratios = pixels
        .filter(|(_, inside)| *inside)
        .map(|((text, behind), _)| {
            let (a, b) = (luminance(*text), luminance(*behind));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        });
    ratios.min_by(f32::total_cmp)
}

fn differences(a: &Pixmap, b: &Pixmap) -> Vec<u8> {
    let pixels = a.pixels().iter().zip(b.pixels());
    let differences = pixels.map(|(a, b)| a.green().abs_diff(b.green()));
    differences.collect()
}

/// How bright a color is for people, from 0 to 1.
fn luminance(color: PremultipliedColorU8) -> f32 {
    let linear = |part: u8| {
        let part = f32::from(part) / 255.0;
        match part <= 0.04045 {
            true => part / 12.92,
            false => ((part + 0.055) / 1.055).powf(2.4),
        }
    };
    0.2126 * linear(color.red()) + 0.7152 * linear(color.green()) + 0.0722 * linear(color.blue())
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Document, Node, NodeKind, PageId, Parent, TextContent};
    use draftnook_text::Fonts;

    /// The contrast of a text with this color, on a white page.
    fn contrast(color: u32, change: impl FnOnce(&mut Document, PageId, NodeId)) -> Option<f32> {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let text = Node {
            kind: NodeKind::Text(TextContent::new("Hamburg")),
            fills: vec![Fill::solid(Color::hex(color))],
            ..Node::rectangle(
                Parent::Page(page),
                "Text",
                Rect::new(10.0, 10.0, 110.0, 40.0),
                Color::hex(0),
            )
        };
        let text = document.add_node(text).unwrap();
        change(&mut document, page, text);
        let mut scene = draftnook_scene::build(&document, page, &Fonts::new());
        scene.background = Some(Color::hex(0xFFFFFF));
        let found = text_contrasts(&scene);
        found
            .iter()
            .find(|found| found.node == text)
            .map(|found| found.ratio)
    }

    fn cover(document: &mut Document, page: PageId, rect: Rect, index: usize, color: u32) {
        let node = Node::rectangle(Parent::Page(page), "Card", rect, Color::hex(color));
        let node = document.add_node(node).unwrap();
        let op = draftnook_doc::Op::Move {
            node,
            parent: Parent::Page(page),
            index,
        };
        document.apply(op).unwrap();
    }

    #[test]
    fn known_pairs_of_colors() {
        for (color, expected) in [
            (0x000000, 21.0),
            (0x767676, 4.54),
            (0x777777, 4.48),
            (0xFF0000, 4.0),
            (0xFFFFFF, 1.0),
        ] {
            let ratio = contrast(color, |_, _, _| {}).unwrap();
            assert!((ratio - expected).abs() < 0.01, "{color:06X}: {ratio}");
        }
    }

    #[test]
    fn the_weakest_visible_place_counts() {
        let whole = Rect::new(0.0, 0.0, 200.0, 60.0);
        let left = Rect::new(0.0, 0.0, 30.0, 60.0);
        // A part of the background is as dark as the text.
        let behind = contrast(0x000000, |document, page, _| {
            cover(document, page, left, 0, 0x222222);
        });
        assert!(behind.unwrap() < 1.4, "{behind:?}");
        // What is in front of the text hides it, so it does not count.
        let front = contrast(0x000000, |document, page, _| {
            cover(document, page, left, 1, 0x222222);
        });
        assert!(front.unwrap() > 20.0, "{front:?}");
        let hidden = contrast(0x000000, |document, page, _| {
            cover(document, page, whole, 1, 0x222222);
        });
        assert_eq!(hidden, None);
        let faint = contrast(0x000000, |document, _, node| {
            let prop = draftnook_doc::Prop::Opacity(0.5);
            document
                .apply(draftnook_doc::Op::Set { node, prop })
                .unwrap();
        });
        assert!((faint.unwrap() - 4.0).abs() < 0.1, "{faint:?}");
    }

    #[test]
    fn large_text_needs_less() {
        assert_eq!(needed_contrast(16.0, 700), 4.5);
        assert_eq!(needed_contrast(19.0, 700), 3.0);
        assert_eq!(needed_contrast(19.0, 600), 4.5);
        assert_eq!(needed_contrast(24.0, 400), 3.0);
    }
}
