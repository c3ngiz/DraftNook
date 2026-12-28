//! The box around the selection, and dragging its edges and corners.

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{NodeId, NodeKind, Op, Transform};
use draftnook_scene::Scene;

use super::{Action, Gesture, HANDLE_REACH};
use crate::layout::group::{place, stretch};
use crate::layout::resize::{Handle, is_turned, line_between, resize, scaled, turned};
use crate::layout::scale::scale_by_handle;
use crate::{Editor, Modifiers};

/// The box with the handles. It is turned if a single rotated layer is selected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionBox {
    /// Leads from the box, whose top left corner is (0, 0), to the page.
    pub transform: Affine,
    pub size: Size,
    /// A line has only its two ends.
    pub is_line: bool,
    pub is_locked: bool,
}

impl SelectionBox {
    /// The upright rectangle around it, on the page.
    pub fn bounds(&self) -> Rect {
        self.transform.transform_rect_bbox(self.size.to_rect())
    }
}

impl Editor {
    /// The box around everything selected.
    /// Nothing while its points are being edited.
    pub fn selection_box(&self) -> Option<SelectionBox> {
        if self.path_edit.is_some() {
            return None;
        }
        self.box_in(self.scene())
    }

    pub(super) fn box_in(&self, scene: &Scene) -> Option<SelectionBox> {
        let items = self.selection.iter().filter_map(|id| scene.item(*id));
        let items: Vec<_> = items.collect();
        if let [item] = items[..] {
            let node = self.document.node(item.node);
            let is_group = node.is_some_and(|node| node.kind.is_group());
            return Some(SelectionBox {
                transform: item.transform,
                size: item.size,
                is_line: self.is_line(item.node),
                // Its two ends are moved in another way, see `connector_ends`.
                is_locked: item.locked
                    || self.is_connector(item.node)
                    || self.is_structure_fixed() && is_group,
            });
        }
        let bounds = items.iter().map(|item| item.bounds());
        let bounds = bounds.reduce(|all, item| all.union(item))?;
        Some(SelectionBox {
            transform: Affine::translate(bounds.origin().to_vec2()),
            size: bounds.size(),
            is_line: false,
            // In an instance, the distances between the layers cannot change.
            is_locked: self.is_structure_fixed() || items.iter().any(|item| item.locked),
        })
    }

    pub(super) fn handle_at(&self, screen: Point) -> Option<Handle> {
        if self.is_typing() || self.dev_mode {
            return None;
        }
        let area = self.selection_box().filter(|area| !area.is_locked)?;
        let point = area.transform.inverse() * self.view.to_page(screen);
        let reach = HANDLE_REACH / self.view.zoom();
        if area.is_line {
            let ends = [(-1, 0.0), (1, area.size.width)];
            let end = ends
                .iter()
                .find(|(_, x)| point.distance(Point::new(*x, 0.0)) <= reach)?;
            return Some(Handle { x: end.0, y: 0 });
        }
        Handle::at(point, area.size, reach)
    }

    pub(crate) fn is_connector(&self, id: NodeId) -> bool {
        let node = self.document.node(id);
        node.is_some_and(|node| node.connector().is_some())
    }

    pub(super) fn is_line(&self, id: NodeId) -> bool {
        let node = self.document.node(id);
        node.is_some_and(|node| matches!(node.kind, NodeKind::Line { .. }))
    }

    /// The direction on the screen in which the pointer could resize the selection here.
    pub fn resize_direction(&self, screen: Point) -> Option<Vec2> {
        let line = match &self.gesture {
            Some(gesture) if let Action::RulerLine(line) = gesture.action => Some(line),
            None if !self.dev_mode && self.handle_at(screen).is_none() => {
                self.ruler_line_at(screen)
            }
            _ => None,
        };
        if let Some(line) = line {
            return Some(line.direction());
        }
        if let Some(direction) = self.layout_handle_direction(screen) {
            return Some(direction);
        }
        let handle = match &self.gesture {
            None if self.tool.selects() => self.handle_at(screen)?,
            Some(gesture)
                if let Action::Resize { handle } | Action::Scale { handle } = gesture.action =>
            {
                handle
            }
            _ => return None,
        };
        let transform = self.selection_box()?.transform;
        let direction = Vec2::new(handle.x.into(), handle.y.into());
        Some(turned(transform, direction))
    }

    pub(super) fn resize(&self, gesture: &Gesture, handle: Handle) -> Option<Vec<Op>> {
        let [id] = self.selection[..] else {
            return self.resize_all(gesture, handle);
        };
        let mut handle = handle;
        let mut ops = vec![];
        if let Some((rest, cells)) = self.resize_cells(gesture, handle, id) {
            ops = cells;
            let Some(rest) = rest else {
                return Some(ops);
            };
            handle = rest;
        }
        let node = self.document.measured(id)?;
        let item = gesture.before.item(id)?;
        let distance = self.resize_snap(gesture, handle).offset;
        let (transform, size) = if self.is_line(id) {
            // The other end stays, and the line may turn in any direction.
            let mut start = item.transform * Point::ZERO;
            let mut end = item.transform * Point::new(item.size.width, 0.0);
            // The dragged point must be the last one, because Shift changes that one.
            let (line, size) = if handle.x < 0 {
                start += distance;
                let (line, size) = line_between(end, start, gesture.modifiers);
                let affine = line.to_affine(size);
                let far = affine * Point::new(size.width, 0.0);
                line_between(far, end, Modifiers::NONE)
            } else {
                end += distance;
                line_between(start, end, gesture.modifiers)
            };
            let to_parent = self.document.to_page(node.parent).inverse();
            (
                line.with_affine(to_parent * line.to_affine(size), size),
                size,
            )
        } else {
            let to_layer = item.transform.inverse();
            let mut distance = turned(to_layer, distance);
            if is_turned(item.transform) {
                // A whole distance on the page is a fraction along the sides.
                distance = distance.round();
            }
            let old = (node.transform, node.size);
            resize(old, handle, distance, gesture.modifiers)
        };
        ops.extend(place(&self.document, id, transform, size));
        ops.extend(self.resize_crop(transform, size));
        Some(ops)
    }

    pub(super) fn drag_scale(&self, gesture: &Gesture, handle: Handle) -> Option<Vec<Op>> {
        let area = self.box_in(&gesture.before)?;
        let to_box = area.transform.inverse();
        let start = to_box * self.view.to_page(gesture.start);
        let distance = to_box * self.view.to_page(gesture.now) - start;
        let alt = gesture.modifiers.alt;
        let (factor, fixed) = scale_by_handle(&area, handle, distance, alt);
        Some(self.scale_around(factor, fixed))
    }

    /// Stretches several layers together with the box around them.
    fn resize_all(&self, gesture: &Gesture, handle: Handle) -> Option<Vec<Op>> {
        let area = self.box_in(&gesture.before)?;
        let distance = self.resize_snap(gesture, handle).offset;
        let origin = area.transform.translation();
        let old = Transform::at(origin.to_point());
        let (new, size) = resize((old, area.size), handle, distance, gesture.modifiers);
        let scale = new.to_affine(size) * stretch(area.size, size) * Affine::translate(-origin);
        let ops = self.top_selection().into_iter().filter_map(|id| {
            let node = self.document.measured(id)?;
            let parent = self.document.to_page(node.parent);
            let (transform, size) = scaled(&node, parent, scale);
            Some(place(&self.document, id, transform, size))
        });
        Some(ops.flatten().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::tests::{NONE, SHIFT, bounds, drag, empty, one_layer};
    use crate::{Command, Tool};

    #[test]
    fn dragging_a_corner_resizes_in_one_step() {
        let mut editor = one_layer(2.0);
        editor.pointer_down((50.0, 50.0).into(), NONE);
        editor.pointer_up();
        assert!(editor.resize_direction((50.0, 50.0).into()).is_none());
        let direction = editor.resize_direction((201.0, 199.0).into());
        assert_eq!(direction, Some(Vec2::new(1.0, 1.0)));
        drag(&mut editor, (201.0, 199.0), (241.0, 179.0), NONE);
        assert_eq!(bounds(&editor), [Rect::new(0.0, 0.0, 120.0, 90.0)]);
        editor.run(Command::Undo);
        assert!(!editor.is_enabled(Command::Undo));
    }

    #[test]
    fn a_line_keeps_one_end_while_the_other_is_dragged() {
        let mut editor = empty();
        editor.tool = Tool::Line;
        drag(&mut editor, (100.0, 100.0), (200.0, 100.0), NONE);
        let ends = |editor: &Editor| {
            let item = &editor.scene().items[0];
            let end = Point::new(item.size.width, 0.0);
            [item.transform * Point::ZERO, item.transform * end].map(|point| point.round())
        };
        drag(&mut editor, (200.0, 100.0), (100.0, 180.0), NONE);
        assert_eq!(
            ends(&editor),
            [(100.0, 100.0).into(), (100.0, 180.0).into()]
        );
        drag(&mut editor, (100.0, 100.0), (20.0, 170.0), SHIFT);
        assert_eq!(ends(&editor)[1], (100.0, 180.0).into());
        assert_eq!(ends(&editor)[0].y, 180.0, "Shift makes it horizontal");
        assert!(editor.resize_direction((60.0, 178.0).into()).is_none());
    }
}
