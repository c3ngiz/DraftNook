//! How layers follow when the frame around them gets another size.

use kurbo::{Size, Vec2};
use serde::{Deserialize, Serialize};

use crate::{Document, Node, NodeId, Transform};

/// Which side of the frame a layer keeps its distance to, in one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Constraint {
    /// Left or top.
    #[default]
    Start,
    /// Right or bottom.
    End,
    /// Both sides, so the layer becomes larger and smaller with the frame.
    Both,
    Center,
    /// Place and size stay the same part of the frame.
    Scale,
}

impl Constraint {
    /// Where the layer starts and how long it is, in a frame that was `old` and is `new`.
    fn apply(self, start: f64, length: f64, old: f64, new: f64) -> (f64, f64) {
        let grown = new - old;
        match self {
            // Calculating would add rounding errors.
            _ if old == new => (start, length),
            Self::Start => (start, length),
            Self::End => (start + grown, length),
            Self::Both => (start, (length + grown).max(0.0)),
            Self::Center => (start + grown / 2.0, length),
            // Without a size, there are no parts.
            Self::Scale if old <= 0.0 => (start, length),
            Self::Scale => (start * new / old, length * new / old),
        }
    }
}

impl Document {
    /// The places and sizes of the layers directly inside of a frame, after its size has
    /// changed. A group has no size of its own, so its layers follow the frame.
    pub fn followed(&self, frame: NodeId, old: Size, new: Size) -> Vec<(NodeId, Transform, Size)> {
        let mut followed = vec![];
        self.follow(frame, Vec2::ZERO, [old, new], &mut followed);
        followed
    }

    /// `offset` leads from the corner of the frame to that of the parent.
    fn follow(
        &self,
        parent: NodeId,
        offset: Vec2,
        sizes: [Size; 2],
        followed: &mut Vec<(NodeId, Transform, Size)>,
    ) {
        let children = self
            .node(parent)
            .into_iter()
            .flat_map(|node| &node.children);
        for (id, node) in children.filter_map(|id| Some((*id, self.node(*id)?))) {
            if self.layout_around(node).is_some() {
                // The auto layout decides about this one.
            } else if !node.kind.is_group() {
                let (transform, size) = place(node, offset, sizes);
                followed.push((id, transform, size));
            } else if node.transform == Transform::at(node.transform.position) {
                // shortcut: a turned group stays where it is, until someone needs more.
                let offset = offset + node.transform.position.to_vec2();
                self.follow(id, offset, sizes, followed);
            }
        }
    }
}

fn place(node: &Node, offset: Vec2, [old, new]: [Size; 2]) -> (Transform, Size) {
    let place = node.transform.to_affine(node.size);
    let bounds = place.transform_rect_bbox(node.size.to_rect()) + offset;
    let [horizontal, vertical] = node.constraints;
    let (x, width) = horizontal.apply(bounds.x0, bounds.width(), old.width, new.width);
    let (y, height) = vertical.apply(bounds.y0, bounds.height(), old.height, new.height);
    let mut transform = node.transform;
    if transform.rotation == 0.0 {
        transform.position = (x - offset.x, y - offset.y).into();
        return (transform, Size::new(width, height));
    }
    // A turned layer would lose its right angles, so it only moves.
    let center = Vec2::new(x + width / 2.0, y + height / 2.0);
    transform.position += center - bounds.center().to_vec2();
    (transform, node.size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NodeKind;
    use crate::{Color, Parent};
    use kurbo::{Point, Rect};

    #[test]
    fn every_constraint_follows_in_its_own_way() {
        // A layer from 20 to 50 in a frame of 100, which becomes 200 or nothing.
        for (constraint, larger, nothing) in [
            (Constraint::Start, (20.0, 30.0), (20.0, 30.0)),
            (Constraint::End, (120.0, 30.0), (-80.0, 30.0)),
            (Constraint::Both, (20.0, 130.0), (20.0, 0.0)),
            (Constraint::Center, (70.0, 30.0), (-30.0, 30.0)),
            (Constraint::Scale, (40.0, 60.0), (0.0, 0.0)),
        ] {
            assert_eq!(constraint.apply(20.0, 30.0, 100.0, 200.0), larger);
            assert_eq!(constraint.apply(20.0, 30.0, 100.0, 0.0), nothing);
        }
        assert_eq!(Constraint::Scale.apply(20.0, 30.0, 0.0, 9.0), (20.0, 30.0));
    }

    #[test]
    fn layers_in_a_group_follow_the_frame() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let frame = document.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let rect = Rect::new(10.0, 10.0, 10.0, 10.0);
        let group = Node::new(Parent::Node(frame), "Group", rect, NodeKind::Group);
        let group = document.add_node(group).unwrap();
        let rect = Rect::new(10.0, 0.0, 40.0, 20.0);
        let mut layer = Node::rectangle(Parent::Node(group), "Layer", rect, Color::hex(0));
        layer.constraints = [Constraint::Scale, Constraint::End];
        let id = document.add_node(layer.clone()).unwrap();
        layer.transform.rotation = 90.0;
        let turned = document.add_node(layer).unwrap();
        let followed = document.followed(frame, Size::new(100.0, 100.0), Size::new(200.0, 150.0));
        let expected = Transform::at(Point::new(30.0, 50.0));
        assert_eq!(followed[0], (id, expected, Size::new(60.0, 20.0)));
        // Its center was at 35 and is at 70 now, seen from the frame.
        assert_eq!(followed[1].0, turned);
        assert_eq!(followed[1].1.position, Point::new(45.0, 50.0));
        assert_eq!(followed[1].2, Size::new(30.0, 20.0));
    }
}
