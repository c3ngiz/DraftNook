//! Drawing the connectors of a board and moving their ends.

use draftnook_doc::kurbo::{Point, Rect, Size};
use draftnook_doc::{
    Anchor, BoardLayer, Connector, Node, NodeId, NodeKind, Op, Parent, Prop, Side, Stroke, Subtree,
};

use super::{Action, Gesture, HANDLE_REACH, INK, Tool};
use crate::Editor;

/// How far beside a shape its dots attract a connector, in screen pixels.
const ATTRACTION: f64 = 20.0;
const LINE_WIDTH: f64 = 2.0;

#[derive(Debug, Clone, Copy)]
pub(super) enum Wiring {
    New(NodeId),
    /// Moves the start or the end of an existing one.
    End {
        id: NodeId,
        index: usize,
    },
}

/// A place where a connector can end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    /// On the page.
    pub at: Point,
    /// A connector would end here.
    pub is_active: bool,
}

impl Editor {
    /// Both ends of the selected connector on the page.
    pub fn connector_ends(&self) -> Option<[Point; 2]> {
        let [id] = self.selection[..] else {
            return None;
        };
        if self.is_typing() || self.dev_mode {
            return None;
        }
        let document = self.shown();
        let line = document.route(id)?;
        let node = document.node(id).filter(|node| !node.locked)?;
        let to_page = document.to_page(node.parent) * node.transform.to_affine(Size::ZERO);
        Some([to_page * *line.first()?, to_page * *line.last()?])
    }

    /// The dots of the shape under the pointer, while a connector is drawn or changed.
    pub fn dots(&self, pointer: Point) -> Vec<Dot> {
        let is_wiring = match &self.gesture {
            Some(gesture) => matches!(gesture.action, Action::Wire(_)),
            None => self.tool == Tool::Connector,
        };
        let Some((node, active)) = self.nearest(pointer).filter(|_| is_wiring) else {
            return vec![];
        };
        let dots = Side::ALL.into_iter().filter_map(|side| {
            Some(Dot {
                at: self.dot(node, side)?,
                is_active: side == active,
            })
        });
        dots.collect()
    }

    pub(super) fn press_wire(&mut self, now: Point) -> Option<Wiring> {
        if self.tool == Tool::Connector {
            return Some(Wiring::New(self.source.reserve_id()));
        }
        let ends = self.connector_ends().filter(|_| self.tool.selects())?;
        let is_near = |at: &Point| self.view.to_screen(*at).distance(now) <= HANDLE_REACH;
        // The end comes first, because both can be at the same place.
        let index = ends.iter().rposition(is_near)?;
        let id = self.selection[0];
        Some(Wiring::End { id, index })
    }

    pub(super) fn drag_wire(&self, gesture: &Gesture, wiring: Wiring) -> Vec<Op> {
        match wiring {
            Wiring::New(id) => {
                let start = self.view.to_page(gesture.start);
                let parent = self.container_at(&gesture.before, start, &[], false);
                let ends = [gesture.start, gesture.now].map(|at| self.anchor(at, parent, None));
                if ends[0] == ends[1] {
                    return vec![];
                }
                let index = self.document.children(parent).map_or(0, <[_]>::len);
                let layer = BoardLayer::Connector(Connector::new(ends));
                let node = Node {
                    strokes: vec![Stroke::solid(INK, LINE_WIDTH)],
                    ..Node::new(parent, layer.name(), Rect::ZERO, NodeKind::Board(layer))
                };
                vec![Op::Insert {
                    subtree: Subtree::single(id, node),
                    parent,
                    index,
                }]
            }
            Wiring::End { id, index } => {
                let Some(mut node) = self.document.node(id).cloned() else {
                    return vec![];
                };
                let end = self.anchor(gesture.now, node.parent, Some(&node));
                if let Some(connector) = node.connector_mut()
                    && connector.ends[1 - index] != end
                {
                    connector.ends[index] = end;
                }
                let prop = Prop::Kind(node.kind);
                vec![Op::Set { node: id, prop }]
            }
        }
    }

    /// Where a connector in this parent ends if the pointer is here.
    fn anchor(&self, screen: Point, parent: Parent, connector: Option<&Node>) -> Anchor {
        if let Some((node, side)) = self.nearest(screen) {
            return Anchor::Layer { node, side };
        }
        let place = connector.map(|node| node.transform.to_affine(Size::ZERO));
        let to_page = self.document.to_page(parent) * place.unwrap_or_default();
        Anchor::Point(to_page.inverse() * self.page_point(screen))
    }

    /// The front shape under the pointer or close to it, and its closest side.
    fn nearest(&self, screen: Point) -> Option<(NodeId, Side)> {
        let page = self.view.to_page(screen);
        let reach = ATTRACTION / self.view.zoom();
        let mut items = self.scene().items.iter().rev();
        let item = items.find(|item| {
            let node = self.document.node(item.node);
            let point = item.transform.inverse() * page;
            item.part.is_none()
                && node.is_some_and(|node| node.is_connectable() && !node.locked)
                && item.size.to_rect().inflate(reach, reach).contains(point)
        })?;
        let distance = |side: &Side| {
            let dot = self.dot(item.node, *side);
            dot.map_or(f64::INFINITY, |dot| dot.distance(page))
        };
        let sides = Side::ALL.into_iter();
        let side = sides.min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        Some((item.node, side))
    }

    fn dot(&self, id: NodeId, side: Side) -> Option<Point> {
        let node = self.document.node(id)?;
        let to_page = self.document.to_page(node.parent) * node.transform.to_affine(node.size);
        Some(to_page * node.dot(side))
    }
}

/// Moves the free ends of a connector with a box that gets another place. The other ends
/// belong to their shapes.
pub(crate) fn place_connector(
    node: &Node,
    old: &Node,
    transform: draftnook_doc::Transform,
    size: Size,
) -> Option<Prop> {
    let to_parent = node.transform.to_affine(Size::ZERO);
    let old_box = old.transform.to_affine(old.size);
    let change = transform.to_affine(size) * crate::group::stretch(old.size, size);
    let change = to_parent.inverse() * change * old_box.inverse() * to_parent;
    let mut node = node.clone();
    for end in &mut node.connector_mut()?.ends {
        if let Anchor::Point(point) = end {
            *point = change * *point;
        }
    }
    Some(Prop::Kind(node.kind))
}
