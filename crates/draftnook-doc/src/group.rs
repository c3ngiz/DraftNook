//! The box of a group. It is never saved, because it follows from the layers inside, and
//! a saved one could become wrong.

use std::borrow::Cow;
use std::collections::BTreeMap;

use kurbo::{Affine, Rect, Size};

use crate::{Document, Node, NodeId, NodeKind, Subtree};

impl Document {
    /// A layer with its real box. This is the node itself, except for groups: they get
    /// the transform and the size of the box around their children. For the coordinates
    /// inside of a group, use the transform of `node`.
    pub fn measured(&self, id: NodeId) -> Option<Cow<'_, Node>> {
        measured(&self.nodes, id)
    }
}

impl Subtree {
    /// See `Document::measured`.
    pub fn measured(&self) -> Option<Cow<'_, Node>> {
        measured(&self.nodes, self.root)
    }
}

fn measured(nodes: &BTreeMap<NodeId, Node>, id: NodeId) -> Option<Cow<'_, Node>> {
    let node = nodes.get(&id)?;
    if node.kind != NodeKind::Group {
        return Some(Cow::Borrowed(node));
    }
    let children = node.children.iter().filter_map(|id| {
        let child = measured(nodes, *id)?;
        let place = child.transform.to_affine(child.size);
        Some(place.transform_rect_bbox(child.size.to_rect()))
    });
    let bounds = children.reduce(|all, child| all.union(child));
    let bounds = bounds.unwrap_or(Rect::ZERO);
    let place = node.transform.to_affine(Size::ZERO) * Affine::translate(bounds.origin().to_vec2());
    let mut node = node.clone();
    node.size = bounds.size();
    node.transform = node.transform.with_affine(place, node.size);
    Some(Cow::Owned(node))
}
