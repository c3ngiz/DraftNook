//! Text layers that get their size from their text.

use draftnook_doc::kurbo::{Affine, Size};
use draftnook_doc::{Node, NodeKind, TextAlign, TextContent, TextSizing, Transform};
use draftnook_text::Fonts;

/// The size of a text layer that follows its text, and the place that belongs to it.
/// `None` if the layer already fits, or is no text.
pub fn fitted(fonts: &Fonts, node: &Node, content: &TextContent) -> Option<(Transform, Size)> {
    let needed = fonts.layout(content, node.size).size;
    let size = match content.sizing {
        // Rounded up, so that a line never breaks because of a rounding error.
        TextSizing::AutoWidth => Size::new(needed.width.ceil(), needed.height),
        TextSizing::AutoHeight => Size::new(node.size.width, needed.height),
        TextSizing::Fixed => node.size,
    };
    if size == node.size {
        return None;
    }
    // Centered text grows to both sides.
    let part = match content.align {
        TextAlign::Left | TextAlign::Justified => 0.0,
        TextAlign::Center => 0.5,
        TextAlign::Right => 1.0,
    };
    let grown = Affine::translate(((node.size.width - size.width) * part, 0.0));
    let place = node.transform.to_affine(node.size) * grown;
    Some((node.transform.with_affine(place, size), size))
}

/// The same for a layer without changes.
pub(crate) fn fitted_node(fonts: &Fonts, node: &Node) -> Option<(Transform, Size)> {
    match &node.kind {
        NodeKind::Text(content) => fitted(fonts, node, content),
        _ => None,
    }
}
