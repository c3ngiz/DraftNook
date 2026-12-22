//! Turns a document into a scene: resolving, auto layout, constraints and hit testing.

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, RoundedRectRadii, Shape, Size};
use draftnook_doc::{Document, Fill, Node, NodeId, NodeKind, PageId};

/// How far curves may differ from the exact shape. At the largest zoom of 6400% this is
/// a sixteenth of a pixel.
const TOLERANCE: f64 = 0.001;

/// A page as a flat list with final positions, from back to front. Drawing, export and
/// hit testing all read this list, so they cannot disagree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub items: Vec<SceneItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneItem {
    pub node: NodeId,
    /// Converts a point of the layer, where (0, 0) is its top left corner, into a point
    /// of the page.
    pub transform: Affine,
    pub size: Size,
    pub path: BezPath,
    pub fills: Vec<Fill>,
}

impl SceneItem {
    /// The smallest upright rectangle around the item, in page coordinates.
    pub fn bounds(&self) -> Rect {
        self.transform.transform_rect_bbox(self.size.to_rect())
    }

    /// Moving the point into the layer is easier than rotating the shape.
    fn contains(&self, page: Point) -> bool {
        self.path.contains(self.transform.inverse() * page)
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

    pub fn item(&self, node: NodeId) -> Option<&SceneItem> {
        self.items.iter().find(|item| item.node == node)
    }

    /// The layer in front at this point of the page. Only its shape counts, so the
    /// corners cut off by rounding are not part of it.
    pub fn hit_test(&self, page: Point) -> Option<NodeId> {
        let item = self.items.iter().rev().find(|item| item.contains(page))?;
        Some(item.node)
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
        scene.items.push(SceneItem {
            node: *id,
            transform,
            size: node.size,
            path: path(node),
            fills: node.fills.clone(),
        });
        add(scene, document, &node.children, transform);
    }
}

fn path(node: &Node) -> BezPath {
    let rect = node.size.to_rect();
    match node.kind {
        NodeKind::Rectangle if node.corner_radii == [0.0; 4] => rect.to_path(TOLERANCE),
        NodeKind::Rectangle => {
            let [top_left, top_right, bottom_right, bottom_left] = node.corner_radii;
            let radii = RoundedRectRadii::new(top_left, top_right, bottom_right, bottom_left);
            // This also limits radii that are too large for the rectangle.
            rect.to_rounded_rect(radii).to_path(TOLERANCE)
        }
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

        let scene = build(&document, document.pages()[0].id);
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
    fn layers_of_other_pages_stay_out() {
        let mut document = Document::new();
        let first = document.add_page("Page 1");
        let second = document.add_page("Page 2");
        let node = rectangle(Parent::Page(second), (0.0, 0.0, 10.0, 10.0));
        document.add_node(node).unwrap();
        assert_eq!(build(&document, first), Scene::default());
    }
}
