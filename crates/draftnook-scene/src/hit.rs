//! Finds the layers at a point, by their exact shape.

use draftnook_doc::kurbo::{ParamCurveNearest, Point, Shape};
use draftnook_doc::{FillRule, NodeId};
use draftnook_vector::closed;

use crate::{Scene, SceneItem, ShapeKind, Siblings, TOLERANCE};

impl SceneItem {
    /// `point` is in the coordinates of the layer.
    fn is_inside(&self, point: Point) -> bool {
        if !self.path.bounding_box().contains(point) {
            return false;
        }
        let winding = closed(&self.path).winding(point);
        match self.fill_rule {
            FillRule::NonZero => winding != 0,
            FillRule::EvenOdd => winding % 2 != 0,
        }
    }

    /// Moving the point into the layer is easier than rotating the shape.
    /// `reach` is how far beside a line the pointer still finds it.
    fn contains(&self, page: Point, reach: f64) -> bool {
        let point = self.transform.inverse() * page;
        let is_line = self.kind == ShapeKind::Open && self.fills.is_empty();
        if !is_line && self.is_inside(point) {
            return true;
        }
        let strokes = self.strokes.iter();
        let beside = strokes
            .map(|stroke| self.kind.outwards(stroke))
            .fold(0.0, f64::max);
        let reach = if is_line { reach.max(beside) } else { beside };
        // Finding the closest point is slow, so only do it where it can succeed.
        reach > 0.0
            && self
                .path
                .bounding_box()
                .inflate(reach, reach)
                .contains(point)
            && self
                .path
                .segments()
                .any(|segment| segment.nearest(point, TOLERANCE).distance_sq <= reach * reach)
    }
}

impl Scene {
    /// The layer in front at this point of the page. Only its shape counts, so the
    /// corners cut off by rounding are not part of it.
    pub fn hit_test(&self, page: Point) -> Option<NodeId> {
        self.hit_path(page, 0.0, &[]).last().copied()
    }

    /// All layers around the one that `hit_test` finds, from the outermost to itself.
    /// `reach` makes thin lines easier to find, in units of the page.
    /// Layers in `ignored` and everything inside them do not count.
    pub fn hit_path(&self, page: Point, reach: f64, ignored: &[NodeId]) -> Vec<NodeId> {
        let mut found = vec![];
        self.hit(
            self.top_items(),
            page,
            reach,
            ignored,
            &mut vec![],
            &mut found,
        );
        found
    }

    /// Every unlocked, visible layer covering `page`, ordered front-to-back (deepest/topmost first).
    pub fn hit_all(&self, page: Point, reach: f64, ignored: &[NodeId]) -> Vec<NodeId> {
        let mut found = vec![];
        self.collect_hits(self.top_items(), page, reach, ignored, &mut found);
        found.reverse();
        found
    }

    fn collect_hits(
        &self,
        items: Siblings,
        page: Point,
        reach: f64,
        ignored: &[NodeId],
        found: &mut Vec<NodeId>,
    ) {
        for (index, item) in items {
            if item.mask.is_some() && !self.covers(index, page) {
                break;
            }
            if item.locked || ignored.contains(&item.node) {
                continue;
            }
            let inside = item.contains(page, reach);
            if inside {
                found.push(item.node);
            }
            if inside || !item.clip {
                self.collect_hits(self.children(index), page, reach, ignored, found);
            }
        }
    }

    /// Whether the layer or anything inside it is at this point.
    fn covers(&self, index: usize, page: Point) -> bool {
        let item = &self.items[index];
        let inside = item.contains(page, 0.0);
        let mut children = self.children(index);
        inside || (!item.clip && children.any(|(index, _)| self.covers(index, page)))
    }

    /// Later items are in front, so the last hit wins.
    fn hit(
        &self,
        items: Siblings,
        page: Point,
        reach: f64,
        ignored: &[NodeId],
        parents: &mut Vec<NodeId>,
        found: &mut Vec<NodeId>,
    ) {
        for (index, item) in items {
            // Nothing after it is visible here.
            if item.mask.is_some() && !self.covers(index, page) {
                break;
            }
            if item.locked || ignored.contains(&item.node) {
                continue;
            }
            parents.push(item.node);
            let inside = item.contains(page, reach);
            if inside {
                found.clone_from(parents);
            }
            if inside || !item.clip {
                self.hit(self.children(index), page, reach, ignored, parents, found);
            }
            parents.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use draftnook_text::Fonts;

    use crate::build;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Document, LineEnd, Node, NodeKind, Op, Parent, Prop, Stroke};

    fn rectangle(parent: Parent, rect: (f64, f64, f64, f64)) -> Node {
        let (x, y, width, height) = rect;
        let rect = Rect::from_origin_size((x, y), (width, height));
        Node::rectangle(parent, "Rectangle", rect, Color::hex(0))
    }

    #[test]
    fn hit_test_finds_the_front_layer_by_its_exact_shape() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let back = rectangle(page, (0.0, 0.0, 100.0, 100.0));
        let back = document.add_node(back).unwrap();
        let mut round = rectangle(page, (50.0, 50.0, 100.0, 100.0));
        round.corner_radii = [20.0, 0.0, 0.0, 0.0];
        let round = document.add_node(round).unwrap();
        // Turned by 45 degrees, the corners reach 70.7 from the center at (300, 50).
        let mut turned = rectangle(page, (250.0, 0.0, 100.0, 100.0));
        turned.transform.rotation = 45.0;
        let turned = document.add_node(turned).unwrap();

        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        for (point, expected) in [
            ((10.0, 10.0), Some(back)),
            ((75.0, 75.0), Some(round)),
            // In the corner that the rounding cuts off, the back layer is visible.
            ((52.0, 52.0), Some(back)),
            ((148.0, 52.0), Some(round)),
            ((150.5, 100.0), None),
            ((300.0, -19.0), Some(turned)),
            ((300.0, -22.0), None),
            ((252.0, 2.0), None),
        ] {
            assert_eq!(scene.hit_test(point.into()), expected, "{point:?}");
        }
    }

    #[test]
    fn frames_hide_what_sticks_out() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let frame = document.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let inside = rectangle(Parent::Node(frame), (80.0, 80.0, 100.0, 20.0));
        let inside = document.add_node(inside).unwrap();
        let open = Node {
            kind: NodeKind::Frame { clip: false },
            ..Node::frame(page, "Open", Rect::new(0.0, 200.0, 100.0, 300.0))
        };
        let open = document.add_node(open).unwrap();
        let sticking = rectangle(Parent::Node(open), (80.0, 80.0, 100.0, 20.0));
        let sticking = document.add_node(sticking).unwrap();

        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        assert_eq!(scene.hit_test((90.0, 90.0).into()), Some(inside));
        assert_eq!(
            scene.hit_path((90.0, 90.0).into(), 0.0, &[]),
            [frame, inside]
        );
        assert_eq!(scene.hit_path((90.0, 90.0).into(), 0.0, &[inside]), [frame]);
        assert_eq!(scene.hit_test((150.0, 90.0).into()), None);
        assert_eq!(scene.hit_test((150.0, 290.0).into()), Some(sticking));
        assert_eq!(scene.bounds(), Some(Rect::new(0.0, 0.0, 180.0, 300.0)));
        let ends: Vec<_> = scene.items.iter().map(|item| item.end).collect();
        assert_eq!(ends, [2, 2, 4, 4]);
        assert!(!scene.items[0].surrounds(Rect::new(80.0, 80.0, 180.0, 100.0)));
        assert!(scene.items[0].surrounds(rect));
    }

    #[test]
    fn hidden_and_locked_include_the_content() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let frame = document.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let inside = rectangle(Parent::Node(frame), (0.0, 0.0, 50.0, 50.0));
        document.add_node(inside).unwrap();
        let mut set = |prop| {
            document.apply(Op::Set { node: frame, prop }).unwrap();
            build(&document, document.pages()[0].id, &Fonts::new())
        };
        let locked = set(Prop::Locked(true));
        assert_eq!(locked.items.len(), 2);
        assert_eq!(locked.hit_test((10.0, 10.0).into()), None);
        assert_eq!(set(Prop::Visible(false)).items, []);
    }

    #[test]
    fn lines_are_found_within_reach() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 50.0, 100.0, 50.0);
        let kind = NodeKind::Line {
            start: LineEnd::Plain,
            end: LineEnd::Plain,
        };
        let mut line = Node::new(page, "Line", rect, kind);
        line.strokes = vec![Stroke::solid(Color::hex(0), 2.0)];
        document.add_node(line).unwrap();
        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        let hit = |y, reach| !scene.hit_path((50.0, y).into(), reach, &[]).is_empty();
        // 4 pixels on the screen are 8 units at 50% and 1 unit at 400%.
        assert!(hit(57.0, 8.0) && !hit(59.0, 8.0));
        assert!(hit(50.9, 1.0) && !hit(51.1, 1.0));
        assert!(hit(50.9, 0.1), "the stroke itself always counts");
    }

    #[test]
    fn hit_all_returns_overlapping_siblings_and_ancestors_front_to_back() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let back = document
            .add_node(rectangle(page, (0.0, 0.0, 100.0, 100.0)))
            .unwrap();
        let frame = document
            .add_node(Node::frame(page, "Card", Rect::new(0.0, 0.0, 100.0, 100.0)))
            .unwrap();
        let child = document
            .add_node(rectangle(Parent::Node(frame), (10.0, 10.0, 80.0, 80.0)))
            .unwrap();
        let mut locked = rectangle(page, (0.0, 0.0, 100.0, 100.0));
        locked.locked = true;
        document.add_node(locked).unwrap();

        let scene = build(&document, document.pages()[0].id, &Fonts::new());
        assert_eq!(
            scene.hit_all((50.0, 50.0).into(), 0.0, &[]),
            vec![child, frame, back]
        );
        assert_eq!(
            scene.hit_all((5.0, 5.0).into(), 0.0, &[]),
            vec![frame, back]
        );
    }
}
