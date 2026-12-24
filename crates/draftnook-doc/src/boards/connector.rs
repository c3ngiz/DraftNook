//! Lines on a board that stay connected with its shapes. Only the two ends are saved. The
//! line between them is calculated each time, so it follows when a shape moves.

use std::collections::BTreeMap;

use kurbo::{Affine, Point, Rect, Vec2};
use serde::{Deserialize, Serialize};

use crate::boards::route::{self, End};
use crate::document::to_page;
use crate::node::is_length;
use crate::{
    BoardLayer, BoardShape, Document, LineEnd, Node, NodeId, NodeKind, Side, TextAlign,
    TextContent, TextSizing,
};

/// Where a connector ends.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Anchor {
    /// In the middle of one side of a layer.
    Layer { node: NodeId, side: Side },
    /// In the coordinates of the connector.
    Point(Point),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Connector {
    /// The start and the end.
    pub ends: [Anchor; 2],
    pub caps: [LineEnd; 2],
    /// Written in the middle of the line.
    pub text: TextContent,
}

impl Connector {
    pub fn new(ends: [Anchor; 2]) -> Self {
        Self {
            ends,
            caps: [LineEnd::Plain, LineEnd::Arrow],
            text: TextContent {
                align: TextAlign::Center,
                sizing: TextSizing::AutoWidth,
                ..TextContent::new("")
            },
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.ends.iter().all(|end| match end {
            Anchor::Point(point) => is_length(point.x.abs()) && is_length(point.y.abs()),
            Anchor::Layer { .. } => true,
        })
    }
}

impl Side {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];

    pub(crate) fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }

    /// The side to which a direction leads.
    fn towards(direction: Vec2) -> Self {
        match direction.x.abs() >= direction.y.abs() {
            true if direction.x < 0.0 => Self::Left,
            true => Self::Right,
            false if direction.y < 0.0 => Self::Top,
            false => Self::Bottom,
        }
    }

    /// Points away from the layer.
    pub fn direction(self) -> Vec2 {
        match self {
            Self::Left => Vec2::new(-1.0, 0.0),
            Self::Right => Vec2::new(1.0, 0.0),
            Self::Top => Vec2::new(0.0, -1.0),
            Self::Bottom => Vec2::new(0.0, 1.0),
        }
    }

    /// The middle of this side.
    pub fn middle(self, rect: Rect) -> Point {
        let half = rect.size().to_vec2() / 2.0;
        let direction = self.direction();
        rect.center() + Vec2::new(direction.x * half.x, direction.y * half.y)
    }
}

impl Node {
    pub fn connector(&self) -> Option<&Connector> {
        match &self.kind {
            NodeKind::Board(BoardLayer::Connector(connector)) => Some(connector),
            _ => None,
        }
    }

    pub fn connector_mut(&mut self) -> Option<&mut Connector> {
        match &mut self.kind {
            NodeKind::Board(BoardLayer::Connector(connector)) => Some(connector),
            _ => None,
        }
    }

    /// Whether a connector can end here. A group is as large as its content, and that could
    /// be the connector itself.
    pub fn is_connectable(&self) -> bool {
        match self.kind {
            NodeKind::Board(_) => self.connector().is_none(),
            NodeKind::Text(_)
            | NodeKind::Rectangle
            | NodeKind::Ellipse { .. }
            | NodeKind::Polygon { .. }
            | NodeKind::Star { .. }
            | NodeKind::Path(_) => true,
            _ => false,
        }
    }

    /// Where a connector ends at this side, in the coordinates of the layer.
    pub fn dot(&self, side: Side) -> Point {
        let mut rect = self.size.to_rect();
        let triangle = BoardShape::Triangle;
        if matches!(&self.kind, NodeKind::Board(BoardLayer::Shape { shape, .. }) if *shape == triangle)
            && matches!(side, Side::Left | Side::Right)
        {
            // At half of its height, a triangle is half as wide.
            rect = rect.inset((-rect.width() / 4.0, 0.0));
        }
        side.middle(rect)
    }
}

impl Document {
    /// The corners of a connector, in its own coordinates.
    pub fn route(&self, id: NodeId) -> Option<Vec<Point>> {
        route(&self.nodes, id)
    }

    /// The connector with a point instead of each layer that `is_lost`. `None` if nothing
    /// changes.
    pub fn released(&self, id: NodeId, is_lost: impl Fn(NodeId) -> bool) -> Option<Connector> {
        let mut connector = self.node(id)?.connector()?.clone();
        let places = ends(&self.nodes, id)?;
        let mut is_changed = false;
        for (end, place) in connector.ends.iter_mut().zip(places) {
            if matches!(end, Anchor::Layer { node, .. } if is_lost(*node)) {
                *end = Anchor::Point(place.point);
                is_changed = true;
            }
        }
        is_changed.then_some(connector)
    }
}

/// Where both ends are, in the coordinates of the connector.
fn ends(nodes: &BTreeMap<NodeId, Node>, id: NodeId) -> Option<[End; 2]> {
    let node = nodes.get(&id)?;
    let on_page = |node: &Node| to_page(nodes, node.parent) * node.transform.to_affine(node.size);
    let from_page: Affine = on_page(node).inverse();
    let place = |end| match end {
        Anchor::Point(point) => End { point, shape: None },
        Anchor::Layer { node, side } => {
            let layer = nodes.get(&node).filter(|layer| layer.is_connectable());
            let place = layer.map(|layer| {
                let place = from_page * on_page(layer);
                let direction = place * side.direction().to_point() - place * Point::ZERO;
                let area = place.transform_rect_bbox(layer.size.to_rect());
                End {
                    point: place * layer.dot(side),
                    shape: Some((area, Side::towards(direction))),
                }
            });
            // Only in a damaged file.
            place.unwrap_or(End {
                point: Point::ZERO,
                shape: None,
            })
        }
    };
    Some(node.connector()?.ends.map(place))
}

pub(crate) fn route(nodes: &BTreeMap<NodeId, Node>, id: NodeId) -> Option<Vec<Point>> {
    let [from, to] = ends(nodes, id)?;
    Some(route::route(from, to))
}
