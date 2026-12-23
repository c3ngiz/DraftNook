//! Auto layout: calculates where the children of a frame lie.
//!
//! The results are never saved, because they follow from the rest of the document. The
//! editor works with a second document that contains them, see `laid_out`.

use draftnook_doc::kurbo::{Point, Size};
use draftnook_doc::{AutoLayout, Direction, Document, Node, NodeId, NodeKind, Op, Parent, Prop};
use draftnook_text::Fonts;
use taffy::prelude::{
    AlignItems, AvailableSpace, Display, FlexDirection, LengthPercentage, TaffyTree, length,
};
use taffy::{Rect, Style, TaffyResult};

/// The same document, but every layer inside of an auto layout has its real position.
pub fn laid_out(document: &Document, _fonts: &Fonts) -> Document {
    let mut document = document.clone();
    let tops = document.pages().iter().flat_map(|page| &page.children);
    let all: Vec<_> = tops
        .flat_map(|id| document.with_descendants(*id))
        .filter(|id| is_root(&document, *id))
        .collect();
    // The inner ones first: a group is as large as the layouts inside of it.
    for root in all.into_iter().rev() {
        let mut tree = Tree::default();
        // Can only fail for nodes that are not in the tree.
        let ops = tree.calculate(&document, root).unwrap_or_default();
        for op in ops {
            // Fails for positions beyond the limit. Such a layer stays where it is.
            _ = document.apply(op);
        }
    }
    document
}

/// The layout of a node, if it arranges its children.
fn layout(node: &Node) -> Option<&AutoLayout> {
    let is_frame = matches!(node.kind, NodeKind::Frame { .. });
    node.layout.as_ref().filter(|_| is_frame)
}

/// Layouts directly inside of each other are calculated together, because their sizes
/// depend on each other.
fn is_root(document: &Document, id: NodeId) -> bool {
    let has_layout = |id| document.node(id).is_some_and(|node| layout(node).is_some());
    let is_nested = match document.node(id).map(|node| node.parent) {
        Some(Parent::Node(parent)) => has_layout(parent),
        _ => false,
    };
    has_layout(id) && !is_nested
}

/// What taffy calculates, and which layer each of its nodes stands for.
#[derive(Default)]
struct Tree {
    taffy: TaffyTree<()>,
    nodes: Vec<(NodeId, taffy::NodeId)>,
}

impl Tree {
    fn calculate(&mut self, document: &Document, root: NodeId) -> TaffyResult<Vec<Op>> {
        // Fractions are fine, and a rounded text would break too early.
        self.taffy.disable_rounding();
        let Some(top) = self.add(document, root)? else {
            return Ok(vec![]);
        };
        let space = taffy::Size {
            width: AvailableSpace::MaxContent,
            height: AvailableSpace::MaxContent,
        };
        self.taffy.compute_layout(top, space)?;
        let mut ops = vec![];
        for (id, item) in &self.nodes {
            let place = self.taffy.layout(*item)?;
            if *id != root {
                let origin = Point::new(exact(place.location.x), exact(place.location.y));
                ops.extend(moved(document, *id, origin));
            }
        }
        Ok(ops)
    }

    /// `None` for hidden layers, which take no space.
    fn add(&mut self, document: &Document, id: NodeId) -> TaffyResult<Option<taffy::NodeId>> {
        let Some(node) = document.measured(id).filter(|node| node.visible) else {
            return Ok(None);
        };
        let mut style = Style {
            size: outer_size(&node),
            flex_shrink: 0.0,
            ..Style::default()
        };
        let item = if let Some(layout) = layout(&node) {
            arrange(&mut style, layout);
            let mut children = vec![];
            for child in &node.children {
                children.extend(self.add(document, *child)?);
            }
            self.taffy.new_with_children(style, &children)?
        } else {
            self.taffy.new_leaf(style)?
        };
        self.nodes.push((id, item));
        Ok(Some(item))
    }
}

/// How a frame arranges its children.
fn arrange(style: &mut Style, layout: &AutoLayout) {
    let gap = to_length(layout.gap);
    let [top, right, bottom, left] = layout.padding.map(to_length);
    style.display = Display::Flex;
    style.flex_direction = match layout.direction {
        Direction::Row => FlexDirection::Row,
        Direction::Column => FlexDirection::Column,
    };
    style.gap = taffy::Size {
        width: gap,
        height: gap,
    };
    style.padding = Rect {
        left,
        right,
        top,
        bottom,
    };
    style.align_items = AlignItems::START;
}

/// A turned layer needs the space of the box around it.
fn outer_size(node: &Node) -> taffy::Size<taffy::Dimension> {
    let size = node.transform.to_affine(node.size);
    let size = size.transform_rect_bbox(node.size.to_rect()).size();
    let Size { width, height } = size;
    taffy::Size {
        width: length(width as f32),
        height: length(height as f32),
    }
}

/// Moves a layer so that the box around it starts at `origin`.
fn moved(document: &Document, id: NodeId, origin: Point) -> Option<Op> {
    let shown = document.measured(id)?;
    let affine = shown.transform.to_affine(shown.size);
    let bounds = affine.transform_rect_bbox(shown.size.to_rect());
    // The box of a group has another transform than the group, but both move together.
    let mut transform = document.node(id)?.transform;
    let position = transform.position + (origin - bounds.origin());
    // Without rounding errors, a second calculation gives exactly the same.
    let round = |value: f64| (value * 1e6).round() / 1e6;
    transform.position = Point::new(round(position.x), round(position.y));
    Some(Op::Set {
        node: id,
        prop: Prop::Transform(transform),
    })
}

fn to_length(value: f64) -> LengthPercentage {
    length(value as f32)
}

/// taffy calculates with about seven digits. Without rounding, 16.1 would come back as
/// 16.100000381.
fn exact(value: f32) -> f64 {
    (f64::from(value) * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::Color;
    use draftnook_doc::kurbo::Rect;

    fn frame(document: &mut Document, parent: Parent, direction: Direction) -> NodeId {
        let rect = Rect::new(5.0, 6.0, 205.0, 106.0);
        let mut node = Node::frame(parent, "Frame", rect);
        node.layout = Some(AutoLayout {
            gap: 8.0,
            padding: [1.0, 2.0, 3.0, 4.0],
            ..AutoLayout::new(direction)
        });
        document.add_node(node).unwrap()
    }

    fn item(document: &mut Document, parent: NodeId, width: f64, height: f64) -> NodeId {
        let rect = Rect::new(-7.0, 500.0, -7.0 + width, 500.0 + height);
        let node = Node::rectangle(Parent::Node(parent), "Item", rect, Color::hex(0));
        document.add_node(node).unwrap()
    }

    fn origin(document: &Document, id: NodeId) -> (f64, f64) {
        let node = document.measured(id).unwrap();
        (node.transform.position.x, node.transform.position.y)
    }

    #[test]
    fn rows_and_columns_can_lie_in_each_other() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let row = frame(&mut document, page, Direction::Row);
        let a = item(&mut document, row, 10.5, 20.0);
        let hidden = item(&mut document, row, 50.0, 50.0);
        let visible = Prop::Visible(false);
        document
            .apply(Op::Set {
                node: hidden,
                prop: visible,
            })
            .unwrap();
        let column = frame(&mut document, Parent::Node(row), Direction::Column);
        let b = item(&mut document, column, 30.0, 16.1);
        let c = item(&mut document, column, 30.0, 30.0);

        let result = laid_out(&document, &Fonts::new());
        assert_eq!(origin(&result, row), (5.0, 6.0));
        assert_eq!(origin(&result, a), (4.0, 1.0));
        assert_eq!(origin(&result, column), (22.5, 1.0));
        assert_eq!(origin(&result, b), (4.0, 1.0));
        assert_eq!(origin(&result, c), (4.0, 25.1));
        // A second time changes nothing.
        assert_eq!(laid_out(&result, &Fonts::new()), result);
    }

    #[test]
    fn groups_and_turned_layers_take_the_space_of_their_box() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let row = frame(&mut document, page, Direction::Row);
        let turned = item(&mut document, row, 10.0, 40.0);
        let mut transform = document.node(turned).unwrap().transform;
        transform.rotation = 90.0;
        let prop = Prop::Transform(transform);
        document.apply(Op::Set { node: turned, prop }).unwrap();
        let rect = Rect::ZERO;
        let group = Node::new(Parent::Node(row), "Group", rect, NodeKind::Group);
        let group = document.add_node(group).unwrap();
        let inside = item(&mut document, group, 30.0, 10.0);

        let result = laid_out(&document, &Fonts::new());
        let place = |id| {
            let node = result.node(id).unwrap();
            let affine = result.to_page(node.parent) * node.transform.to_affine(node.size);
            affine.transform_rect_bbox(node.size.to_rect())
        };
        // On the page, so the place of the frame comes on top.
        let near = |a: Rect, b: Rect| (a.origin() - b.origin()).hypot() < 1e-3;
        assert!(near(place(turned), Rect::new(9.0, 7.0, 49.0, 17.0)));
        assert!(near(place(inside), Rect::new(57.0, 7.0, 87.0, 17.0)));
    }

    #[test]
    fn the_deepest_nesting_fits_on_the_stack() {
        let mut document = Document::new();
        let mut parent = Parent::Page(document.add_page("Page 1"));
        for _ in 0..100 {
            parent = Parent::Node(frame(&mut document, parent, Direction::Row));
        }
        // The threads of tests have 2 MB, like the one that exports.
        assert_eq!(laid_out(&document, &Fonts::new()).pages().len(), 1);
    }
}
