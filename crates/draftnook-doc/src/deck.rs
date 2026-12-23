//! Presentations. Slides are ordinary frames, so everything that works in a design works on
//! a slide, too.

use kurbo::{Point, Size};

use crate::{Document, DocumentKind, Node, NodeId, NodeKind, Op, OpError, Parent, Prop, Subtree};

pub const SLIDE_SIZE: Size = Size::new(1920.0, 1080.0);
/// Between two slides.
const GAP: f64 = 200.0;
const COLUMNS: usize = 4;

impl Document {
    /// From the first to the last: all frames directly on the page. Other documents have none.
    pub fn slides(&self) -> Vec<NodeId> {
        let page = self.pages().first();
        let page = page.filter(|_| self.kind() == DocumentKind::Deck);
        let layers = page.map_or(&[][..], |page| &page.children).iter();
        let is_slide = |id: &&NodeId| {
            let node = self.node(**id);
            node.is_some_and(|node| matches!(node.kind, NodeKind::Frame { .. }))
        };
        layers.filter(is_slide).copied().collect()
    }

    /// An empty one, which is not part of the document yet.
    pub fn new_slide(&self) -> Option<Node> {
        let page = Parent::Page(self.pages().first()?.id);
        Some(Node::frame(page, "Slide", SLIDE_SIZE.to_rect()))
    }

    /// A deck has at least one slide, and all of them lie in their order. Does what is missing
    /// for that, and returns it.
    pub fn tidy_slides(&mut self) -> Result<Vec<Op>, OpError> {
        let mut ops = vec![];
        if self.kind() != DocumentKind::Deck {
            return Ok(ops);
        }
        if self.slides().is_empty()
            && let Some(slide) = self.new_slide()
        {
            let op = Op::Insert {
                parent: slide.parent,
                index: 0,
                subtree: Subtree::single(self.reserve_id(), slide),
            };
            self.apply(op.clone())?;
            ops.push(op);
        }
        for (index, node) in self.slides().into_iter().enumerate() {
            let Some(mut transform) = self.node(node).map(|slide| slide.transform) else {
                continue;
            };
            if transform.position != place(index) {
                transform.position = place(index);
                let prop = Prop::Transform(transform);
                self.apply(Op::Set {
                    node,
                    prop: prop.clone(),
                })?;
                ops.push(Op::Set { node, prop });
            }
        }
        Ok(ops)
    }
}

/// Row by row, like the lines of a text.
fn place(index: usize) -> Point {
    let (column, row) = (index % COLUMNS, index / COLUMNS);
    Point::new(
        column as f64 * (SLIDE_SIZE.width + GAP),
        row as f64 * (SLIDE_SIZE.height + GAP),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Rect;

    #[test]
    fn a_deck_starts_with_a_slide() {
        let mut deck = Document::of_kind(DocumentKind::Deck);
        assert_eq!(deck.tidy_slides(), Ok(vec![]));
        let page = Parent::Page(deck.add_page("Page 1"));
        assert_eq!(deck.tidy_slides().unwrap().len(), 1);
        assert_eq!(deck.tidy_slides(), Ok(vec![]));

        let rect = Rect::new(5.0, 5.0, 10.0, 10.0);
        let kind = NodeKind::Rectangle;
        deck.add_node(Node::new(page, "Not a slide", rect, kind));
        let second = deck.add_node(Node::frame(page, "Slide", rect)).unwrap();
        assert_eq!(deck.tidy_slides().unwrap().len(), 1);
        assert_eq!(deck.slides().len(), 2);
        assert_eq!(deck.node(second).unwrap().transform.position.x, 2120.0);

        let mut design = Document::new();
        design.add_page("Page 1");
        assert_eq!(design.tidy_slides(), Ok(vec![]));
    }
}
