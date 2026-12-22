//! Turns a document into a scene: resolving, auto layout, constraints and hit testing.

use draftnook_doc::kurbo::{Affine, Rect, Size};
use draftnook_doc::{Document, Fill, NodeId, NodeKind, PageId};

/// A page as a flat list with final positions, from back to front. Drawing, export and
/// hit testing all read this list, so they cannot disagree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub items: Vec<SceneItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneItem {
    pub node: NodeId,
    /// Converts a point of the shape into a point of the page.
    pub transform: Affine,
    pub shape: Shape,
    pub fills: Vec<Fill>,
}

/// An outline that starts at (0, 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Rectangle(Size),
}

impl SceneItem {
    /// The smallest upright rectangle around the item, in page coordinates.
    pub fn bounds(&self) -> Rect {
        let Shape::Rectangle(size) = self.shape;
        self.transform.transform_rect_bbox(size.to_rect())
    }
}

impl Scene {
    /// The smallest rectangle around everything, or `None` for an empty page.
    pub fn bounds(&self) -> Option<Rect> {
        self.items
            .iter()
            .map(SceneItem::bounds)
            .reduce(|all, item| all.union(item))
    }
}

/// A page that does not exist gives an empty scene.
pub fn build(document: &Document, page: PageId) -> Scene {
    let mut scene = Scene::default();
    if let Some(page) = document.page(page) {
        add(&mut scene, document, &page.children, Affine::IDENTITY);
    }
    scene
}

fn add(scene: &mut Scene, document: &Document, nodes: &[NodeId], parent: Affine) {
    for id in nodes {
        let Some(node) = document.node(*id) else {
            continue;
        };
        let transform = parent * node.transform.to_affine(node.size);
        let shape = match node.kind {
            NodeKind::Rectangle => Shape::Rectangle(node.size),
        };
        scene.items.push(SceneItem {
            node: *id,
            transform,
            shape,
            fills: node.fills.clone(),
        });
        add(scene, document, &node.children, transform);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, Node, Parent};

    fn rectangle(parent: Parent, rect: (f64, f64, f64, f64)) -> Node {
        let (x, y, width, height) = rect;
        let rect = Rect::from_origin_size((x, y), (width, height));
        Node::rectangle(parent, "Rectangle", rect, Color::hex(0))
    }

    #[test]
    fn items_go_from_back_to_front() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = (0.0, 0.0, 10.0, 10.0);
        let back = document.add_node(rectangle(page, rect)).unwrap();
        let front = document.add_node(rectangle(page, rect)).unwrap();
        let inside_back = document
            .add_node(rectangle(Parent::Node(back), rect))
            .unwrap();

        let scene = build(&document, document.pages()[0].id);
        let order: Vec<_> = scene.items.iter().map(|item| item.node).collect();
        assert_eq!(order, [back, inside_back, front]);
    }

    #[test]
    fn positions_add_up() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let outer = rectangle(page, (100.0, 50.0, 80.0, 80.0));
        let outer = document.add_node(outer).unwrap();
        let inner = rectangle(Parent::Node(outer), (10.0, 5.0, 20.0, 30.0));
        document.add_node(inner).unwrap();

        let scene = build(&document, document.pages()[0].id);
        assert_eq!(scene.items[1].bounds(), Rect::new(110.0, 55.0, 130.0, 85.0));
        assert_eq!(scene.bounds(), Some(Rect::new(100.0, 50.0, 180.0, 130.0)));
    }

    #[test]
    fn bounds_include_the_rotation() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut node = rectangle(page, (0.0, 0.0, 100.0, 40.0));
        node.transform.rotation = 90.0;
        document.add_node(node).unwrap();

        let bounds = build(&document, document.pages()[0].id).items[0].bounds();
        let expected = Rect::new(30.0, -30.0, 70.0, 70.0);
        assert!((bounds.x0 - expected.x0).abs() < 1e-9, "{bounds:?}");
        assert!((bounds.y1 - expected.y1).abs() < 1e-9, "{bounds:?}");
    }

    #[test]
    fn layers_of_other_pages_stay_out() {
        let mut document = Document::new();
        let first = document.add_page("Page 1");
        let second = document.add_page("Page 2");
        let node = rectangle(Parent::Page(second), (0.0, 0.0, 10.0, 10.0));
        document.add_node(node).unwrap();
        assert_eq!(build(&document, first), Scene::default());
    }
}
