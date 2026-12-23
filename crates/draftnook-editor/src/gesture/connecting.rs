//! Lines from a layer to the screen that it leads to in a prototype.

use draftnook_doc::kurbo::{CubicBez, Point, Rect, Vec2};
use draftnook_doc::{Action, Interaction, NodeId, Op, Prop, Side, Transition, Trigger};

use super::{Gesture, HANDLE_REACH};
use crate::Editor;

/// How far the handle is beside the layer, in screen pixels.
const HANDLE_DISTANCE: f64 = 16.0;
/// How far a line goes straight before it bends, at least and at most, in units of the page.
const BEND: (f64, f64) = (40.0, 240.0);

/// One action of a layer that leads to another one.
#[derive(Debug, Clone, PartialEq)]
pub struct Connection {
    pub layer: NodeId,
    /// The position of the interaction in the layer, and of the action in its `all_actions`.
    pub index: [usize; 2],
    pub target: NodeId,
    /// On the page.
    pub line: CubicBez,
}

/// `None` as the index stands for a new connection.
#[derive(Debug, Clone, Copy)]
pub(super) struct Connecting {
    layer: NodeId,
    index: Option<[usize; 2]>,
}

/// The connection that is being dragged.
#[derive(Debug, Clone, PartialEq)]
pub struct DraggedConnection {
    pub line: CubicBez,
    pub target: Option<NodeId>,
}

impl Editor {
    /// All connections of the selection and of what is inside of it. Without a selection,
    /// those of the entire page.
    pub fn connections(&self) -> Vec<Connection> {
        let document = &self.document;
        let page = document.page(self.page);
        if !self.is_prototyping || self.dev_mode {
            return vec![];
        }
        let roots = match self.selection.is_empty() {
            true => page.map_or(&[][..], |page| &page.children),
            false => &self.selection,
        };
        let layers = roots.iter().flat_map(|id| document.with_descendants(*id));
        let dragged = self
            .connecting()
            .map(|dragged| (dragged.layer, dragged.index));
        let mut found = vec![];
        for layer in layers {
            let Some(node) = document.node(layer) else {
                continue;
            };
            for (interaction, entry) in node.interactions.iter().enumerate() {
                for (position, action) in entry.all_actions().into_iter().enumerate() {
                    let index = [interaction, position];
                    if dragged == Some((layer, Some(index)))
                        || !document.is_possible(self.page, action)
                    {
                        continue;
                    }
                    let target = action.target().flatten();
                    let line = target.and_then(|target| {
                        let line = connect(self.page_rect(layer)?, self.page_rect(target)?);
                        Some((target, line))
                    });
                    found.extend(line.map(|(target, line)| Connection {
                        layer,
                        index,
                        target,
                        line,
                    }));
                }
            }
        }
        // A layer inside of another selected one would be there twice.
        found.sort_by_key(|connection| (connection.layer, connection.index));
        found.dedup();
        found
    }

    /// Where to start a new connection, on the screen.
    pub fn connect_handle(&self) -> Option<Point> {
        let [layer] = *self.selection else {
            return None;
        };
        if !self.is_prototyping || self.dev_mode || self.is_typing() || !self.tool.selects() {
            return None;
        }
        let place = self.page_rect(layer)?;
        let edge = self.view.to_screen(Point::new(place.x1, place.center().y));
        Some(edge + Vec2::new(HANDLE_DISTANCE, 0.0))
    }

    /// The line that follows the pointer.
    pub fn dragged_connection(&self) -> Option<DraggedConnection> {
        let gesture = self.gesture.as_ref()?;
        let connecting = self.connecting()?;
        let target = self.target_under(connecting, gesture.now);
        let pointer = self.view.to_page(gesture.now);
        let end = match target {
            Some(target) => self.page_rect(target)?,
            None => Rect::from_points(pointer, pointer),
        };
        let line = connect(self.page_rect(connecting.layer)?, end);
        Some(DraggedConnection { line, target })
    }

    pub(super) fn press_connection(&self, now: Point) -> Option<Connecting> {
        let is_near = |at: Point| at.distance(now) <= HANDLE_REACH + 2.0;
        if let Some(layer) = self.selection.first()
            && self.connect_handle().is_some_and(is_near)
        {
            return Some(Connecting {
                layer: *layer,
                index: None,
            });
        }
        let connections = self.connections();
        let near = connections
            .iter()
            .find(|connection| is_near(self.view.to_screen(connection.line.p3)))?;
        Some(Connecting {
            layer: near.layer,
            index: Some(near.index),
        })
    }

    /// Without a target, an old connection disappears.
    pub(super) fn drag_connection(&self, gesture: &Gesture, connecting: Connecting) -> Vec<Op> {
        let target = self.target_under(connecting, gesture.now);
        let Some(node) = self.document.node(connecting.layer) else {
            return vec![];
        };
        let mut interactions = node.interactions.clone();
        match (connecting.index, target) {
            (None, None) => return vec![],
            (None, target) => interactions.push(Interaction {
                trigger: Trigger::Click,
                actions: vec![Action::Navigate {
                    target,
                    transition: Transition::default(),
                }],
            }),
            (Some([interaction, action]), target) => {
                let Some(entry) = interactions.get_mut(interaction) else {
                    return vec![];
                };
                if target.is_none() {
                    entry.remove_action(action);
                    if entry.actions.is_empty() {
                        interactions.remove(interaction);
                    }
                } else if let Some(old) = entry.action_mut(action).and_then(Action::target_mut) {
                    *old = target;
                }
            }
        }
        vec![Op::Set {
            node: connecting.layer,
            prop: Prop::Interactions(interactions),
        }]
    }

    fn connecting(&self) -> Option<Connecting> {
        match self.gesture.as_ref()?.action {
            super::Action::Connect(connecting) => Some(connecting),
            _ => None,
        }
    }

    fn target_under(&self, connecting: Connecting, now: Point) -> Option<NodeId> {
        let action = connecting.index.and_then(|[interaction, action]| {
            let node = self.document.node(connecting.layer)?;
            let interaction = node.interactions.get(interaction)?;
            interaction.all_actions().get(action).copied()
        });
        let targets = self.targets(connecting.layer, action.unwrap_or(&Action::Back));
        let path = self.scene().hit_path(self.view.to_page(now), 0.0, &[]);
        path.into_iter().rev().find(|id| targets.contains(id))
    }

    fn page_rect(&self, layer: NodeId) -> Option<Rect> {
        let item = self.scene().item(layer)?;
        Some(item.transform.transform_rect_bbox(item.size.to_rect()))
    }
}

/// The sides that face each other: beside each other if there is more room between them that
/// way, or else above each other.
fn sides(from: Rect, to: Rect) -> [Side; 2] {
    let right = to.x0 - from.x1;
    let left = from.x0 - to.x1;
    let below = to.y0 - from.y1;
    let above = from.y0 - to.y1;
    if right.max(left) >= below.max(above) {
        match right >= left {
            true => [Side::Right, Side::Left],
            false => [Side::Left, Side::Right],
        }
    } else {
        match below >= above {
            true => [Side::Bottom, Side::Top],
            false => [Side::Top, Side::Bottom],
        }
    }
}

/// A curve that leaves and arrives at a right angle.
fn connect(from: Rect, to: Rect) -> CubicBez {
    let end = |place: Rect, side| {
        let center = place.center();
        match side {
            Side::Left => (Point::new(place.x0, center.y), Vec2::new(-1.0, 0.0)),
            Side::Right => (Point::new(place.x1, center.y), Vec2::new(1.0, 0.0)),
            Side::Top => (Point::new(center.x, place.y0), Vec2::new(0.0, -1.0)),
            Side::Bottom => (Point::new(center.x, place.y1), Vec2::new(0.0, 1.0)),
        }
    };
    let [first, last] = sides(from, to);
    let (start, away) = end(from, first);
    let (stop, before) = end(to, last);
    let bend = (start.distance(stop) / 2.0).clamp(BEND.0, BEND.1);
    CubicBez::new(start, start + away * bend, stop + before * bend, stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Modifiers;
    use draftnook_doc::{Document, Node, Parent};

    #[test]
    fn a_line_joins_the_sides_that_face_each_other() {
        let from = Rect::new(0.0, 0.0, 100.0, 100.0);
        for (x, y, start, end) in [
            (200.0, 50.0, (100.0, 50.0), (200.0, 100.0)),
            (-300.0, 0.0, (0.0, 50.0), (-200.0, 50.0)),
            (50.0, 300.0, (50.0, 100.0), (100.0, 300.0)),
            (0.0, -300.0, (50.0, 0.0), (50.0, -200.0)),
            // There is more room below than beside.
            (120.0, 300.0, (50.0, 100.0), (170.0, 300.0)),
        ] {
            let to = Rect::new(x, y, x + 100.0, y + 100.0);
            let line = connect(from, to);
            assert_eq!((line.p0, line.p3), (start.into(), end.into()));
        }
    }

    #[test]
    fn dragging_adds_moves_and_removes_a_connection() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut add = |name, x| {
            let node = Node::frame(page, name, Rect::new(x, 0.0, x + 100.0, 100.0));
            document.add_node(node).unwrap()
        };
        let first = add("First", 0.0);
        let second = add("Second", 200.0);
        let third = add("Third", 400.0);
        let mut editor = Editor::new(document);
        editor.is_prototyping = true;
        editor.select(first);
        let drag = |editor: &mut Editor, from: Point, to: (f64, f64)| {
            editor.pointer_down(from, Modifiers::NONE);
            editor.pointer_move(to.into(), Modifiers::NONE);
            editor.pointer_up();
        };
        let targets = |editor: &Editor| -> Vec<_> {
            let connections = editor.connections();
            connections
                .iter()
                .map(|connection| connection.target)
                .collect()
        };

        let handle = editor.connect_handle().unwrap();
        drag(&mut editor, handle, (150.0, 50.0));
        assert!(targets(&editor).is_empty());
        drag(&mut editor, handle, (250.0, 50.0));
        assert_eq!(targets(&editor), [second]);

        let end = editor.connections()[0].line.p3;
        drag(&mut editor, end, (450.0, 50.0));
        assert_eq!(targets(&editor), [third]);
        let end = editor.connections()[0].line.p3;
        drag(&mut editor, end, (250.0, 500.0));
        assert!(targets(&editor).is_empty());
        assert!(
            editor
                .document()
                .node(first)
                .unwrap()
                .interactions
                .is_empty()
        );
        editor.run(crate::Command::Undo);
        assert_eq!(targets(&editor), [third]);
    }
}
