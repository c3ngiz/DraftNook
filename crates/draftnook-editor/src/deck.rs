//! Working with the slides of a deck.

use draftnook_doc::{DocumentKind, NodeId, Op, Parent, Prop, Subtree, TextContent};

use crate::Editor;

impl Editor {
    /// The slide with the first selected layer, or else the one in the middle of the canvas.
    pub fn current_slide(&self) -> Option<NodeId> {
        let slides = self.document().slides();
        let selected = self.selection().first();
        let selected = selected.and_then(|id| {
            let mut slides = slides.iter();
            slides.find(|slide| self.document().with_descendants(**slide).contains(id))
        });
        let center = self.page_point(self.canvas_size().to_rect().center());
        let distance = |slide: &&NodeId| {
            let item = self.scene().item(**slide);
            item.map_or(f64::MAX, |item| item.bounds().center().distance(center))
        };
        let nearest = || {
            let slides = slides.iter();
            slides.min_by(|a, b| distance(a).total_cmp(&distance(b)))
        };
        selected.or_else(nearest).copied()
    }

    /// Selects it and shows nothing else.
    pub fn show_slide(&mut self, slide: NodeId) {
        self.show_layer(self.page(), slide);
    }

    /// Slides are seen from far away.
    pub(crate) fn new_text_size(&self) -> f64 {
        match self.document().kind() {
            DocumentKind::Deck => 48.0,
            _ => TextContent::DEFAULT_SIZE,
        }
    }

    /// Behind the current one.
    pub(crate) fn add_slide(&mut self) {
        let place = self.current_slide();
        let place = place.and_then(|slide| self.document().place(slide));
        let (Some(slide), Some((parent, index))) = (self.document().new_slide(), place) else {
            return;
        };
        let id = self.reserve_id();
        self.commit(vec![Op::Insert {
            subtree: Subtree::single(id, slide),
            parent,
            index: index + 1,
        }]);
        self.show_slide(id);
    }

    /// Everything until `finish_notes` becomes one undo step.
    pub fn write_notes(&mut self, slide: NodeId, notes: String) {
        let joins = self.writing == Some((slide, self.position()));
        let prop = Prop::Notes(notes);
        self.change(vec![Op::Set { node: slide, prop }], joins);
        self.writing = Some((slide, self.position()));
    }

    pub fn finish_notes(&mut self) {
        self.writing = None;
    }

    /// `to` is its new place in the list of slides.
    pub fn move_slide(&mut self, slide: NodeId, to: usize) {
        let slides = self.document().slides();
        let from = slides.iter().position(|other| *other == slide);
        let target = slides
            .get(to)
            .and_then(|other| self.document().place(*other));
        // Other layers can lie between two slides, so the place of the slide there counts.
        if from != Some(to)
            && let Some((parent @ Parent::Page(_), index)) = target
        {
            self.commit(vec![Op::Move {
                node: slide,
                parent,
                index,
            }]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::{Point, Rect};
    use draftnook_doc::{Document, Node};

    #[test]
    fn slides_can_be_added_and_moved() {
        let mut deck = Editor::new(Document::of_kind(DocumentKind::Deck));
        let first = deck.document().slides()[0];
        deck.run(Command::AddSlide);
        deck.run(Command::AddSlide);
        let third = deck.current_slide().unwrap();
        deck.show_slide(first);
        // Nothing is selected, but the first one is still in the middle.
        deck.selection.clear();
        assert_eq!(deck.current_slide(), Some(first));
        deck.run(Command::AddSlide);
        let second = deck.selection()[0];
        let slides = deck.document().slides();
        assert_eq!((slides.len(), slides[1], slides[3]), (4, second, third));

        for (slide, to) in [(first, 3), (third, 0), (second, 1), (second, 9)] {
            let mut expected = deck.document().slides();
            if to < 4 {
                expected.retain(|other| *other != slide);
                expected.insert(to, slide);
            }
            deck.move_slide(slide, to);
            assert_eq!(deck.document().slides(), expected);
        }
        let place = deck.document().node(third).unwrap().transform.position;
        assert_eq!(place, Point::ZERO);

        // A layer on a slide belongs to it.
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let kind = draftnook_doc::NodeKind::Rectangle;
        let node = Node::new(Parent::Node(first), "Box", rect, kind);
        let layer = deck.source.add_node(node).unwrap();
        deck.refresh();
        deck.select(layer);
        assert_eq!(deck.current_slide(), Some(first));
    }

    #[test]
    fn notes_are_one_undo_step_per_session() {
        let mut deck = Editor::new(Document::of_kind(DocumentKind::Deck));
        let slide = deck.document().slides()[0];
        let notes = |deck: &Editor| deck.document().node(slide).unwrap().notes.clone();
        for text in ["S", "Sa", "Say"] {
            deck.write_notes(slide, text.to_owned());
        }
        deck.finish_notes();
        deck.write_notes(slide, "Say hello".to_owned());
        deck.run(Command::Undo);
        assert_eq!(notes(&deck), "Say");
        deck.write_notes(slide, "Say hi".to_owned());
        deck.run(Command::Undo);
        assert_eq!(notes(&deck), "Say");
        deck.run(Command::Undo);
        assert_eq!(notes(&deck), "");
    }
}
