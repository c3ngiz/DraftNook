//! Which layers a gesture can snap to, and how far it gets.

use draftnook_doc::kurbo::{Point, Rect, Vec2};
use draftnook_doc::{NodeId, Parent};
use draftnook_scene::SceneItem;

use super::{Action, Gesture, Moving};
use crate::resize::{Handle, is_turned};
use crate::snap::{self, Snap, snap};
use crate::{Editor, Tool};

/// How close an edge must be to snap to another one, in screen pixels.
pub(super) const SNAP_REACH: f64 = 6.0;

impl Editor {
    /// Where the dragged layer meets others.
    pub fn guides(&self) -> Snap {
        let Some(gesture) = self.gesture.as_ref().filter(|gesture| gesture.moved) else {
            return Snap::default();
        };
        match &gesture.action {
            Action::Draw { .. } => self.draw_snap(gesture).1,
            Action::Move(moving) if self.insertion(gesture, moving).is_some() => Snap::default(),
            Action::Move(moving) => self.move_snap(gesture, moving),
            Action::Resize { handle } => self.resize_snap(gesture, *handle),
            Action::Points { pressed } => {
                let drag = self.points_snap(gesture, *pressed);
                drag.map(|(_, snap)| snap).unwrap_or_default()
            }
            Action::Scale { .. }
            | Action::Rotate
            | Action::Connect(_)
            | Action::Wire(_)
            | Action::RulerLine(_)
            | Action::Crop { .. }
            | Action::Gradient(_)
            | Action::BlurEnd { .. }
            | Action::Pen { .. }
            | Action::Pencil { .. }
            | Action::Erase { .. }
            | Action::CurveHandle { .. }
            | Action::Bend { .. }
            | Action::PointMarquee { .. }
            | Action::Marquee { .. } => Snap::default(),
        }
    }

    /// How far the pointer has moved on the page.
    pub(super) fn distance(&self, gesture: &Gesture) -> Vec2 {
        let start = self.view.to_page(gesture.start);
        let distance = self.view.to_page(gesture.now) - start;
        self.to_pixel(distance.to_point()).to_vec2()
    }

    /// Changes the distance so that the point ends at a pixel. It can start between two.
    pub(super) fn whole(&self, start: Point, distance: Vec2) -> Vec2 {
        let whole = self.to_pixel(start + distance) - start;
        // Nothing moves in a direction without a distance.
        let axis = |whole: f64, old: f64| if old == 0.0 { 0.0 } else { whole };
        Vec2::new(axis(whole.x, distance.x), axis(whole.y, distance.y))
    }

    /// How far the dragged layers move, and the guides that belong to it.
    pub(super) fn move_snap(&self, gesture: &Gesture, moving: &Moving) -> Snap {
        let mut distance = self.distance(gesture);
        let items = moving.layers.iter();
        let bounds = items.filter_map(|id| Some(gesture.before.item(*id)?.bounds()));
        let Some(bounds) = bounds.reduce(|all, item| all.union(item)) else {
            return Snap {
                offset: distance,
                ..Snap::default()
            };
        };
        let is_horizontal = distance.x.abs() >= distance.y.abs();
        if gesture.modifiers.shift {
            match is_horizontal {
                true => distance.y = 0.0,
                false => distance.x = 0.0,
            }
        }
        distance = self.whole(bounds.origin(), distance);
        let mut dragged = snap::Moving::all(bounds + distance);
        if gesture.modifiers.shift {
            match is_horizontal {
                true => dragged.y.clear(),
                false => dragged.x.clear(),
            }
        }
        let parent = moving
            .layers
            .first()
            .and_then(|id| self.document.place(*id));
        let parent = self
            .new_container(gesture, moving)
            .or(parent.map(|(parent, _)| parent));
        let mut snap = self.snap(gesture, &dragged, parent, &moving.layers);
        snap.offset += distance;
        snap
    }

    /// Like `move_snap`, for the corner or side that is being dragged.
    pub(super) fn resize_snap(&self, gesture: &Gesture, handle: Handle) -> Snap {
        let mut distance = self.distance(gesture);
        let nothing = Snap {
            offset: distance,
            ..Snap::default()
        };
        let Some(area) = self.box_in(&gesture.before) else {
            return nothing;
        };
        // The side of a turned layer is not in line with anything. And with Shift, the
        // corner does not follow the pointer.
        if gesture.modifiers.shift || (is_turned(area.transform) && !area.is_line) {
            return nothing;
        }
        let side = |handle: i8, length: f64| length * f64::from(handle + 1) / 2.0;
        let point = Point::new(
            side(handle.x, area.size.width),
            side(handle.y, area.size.height),
        );
        let point = area.transform * point;
        if !area.is_line {
            distance = self.whole(point, distance);
        }
        let point = point + distance;
        let mut dragged = snap::Moving {
            bounds: Rect::from_points(point, point),
            x: vec![point.x],
            y: vec![point.y],
        };
        if !area.is_line {
            let direction = Point::new(handle.x.into(), handle.y.into());
            let direction = area.transform * direction - area.transform * Point::ZERO;
            dragged.x.retain(|_| direction.x.abs() > 1e-6);
            dragged.y.retain(|_| direction.y.abs() > 1e-6);
        }
        let parent = self
            .selection
            .first()
            .and_then(|id| self.document.place(*id));
        let parent = parent.map(|(parent, _)| parent);
        let mut snap = self.snap(gesture, &dragged, parent, &self.selection);
        snap.offset += distance;
        snap
    }

    /// Where the drawn layer ends, and the guides that belong to it.
    pub(super) fn draw_snap(&self, gesture: &Gesture) -> (Point, Snap) {
        if gesture.modifiers.shift {
            return (self.page_point(gesture.now), Snap::default());
        }
        self.snap_point(gesture, gesture.now)
    }

    pub(super) fn snap_point(&self, gesture: &Gesture, screen: Point) -> (Point, Snap) {
        let point = self.page_point(screen);
        let dragged = snap::Moving {
            bounds: Rect::from_points(point, point),
            x: vec![point.x],
            y: vec![point.y],
        };
        let start = self.page_point(gesture.start);
        let is_section = matches!(
            gesture.action,
            Action::Draw {
                tool: Tool::Section,
                ..
            }
        );
        let parent = self.container_at(&gesture.before, start, &[], is_section);
        let snap = self.snap(gesture, &dragged, Some(parent), &[]);
        (point + snap.offset, snap)
    }

    /// Snaps to the visible layers inside `parent` and to its own edges. Ctrl turns this
    /// off.
    fn snap(
        &self,
        gesture: &Gesture,
        dragged: &snap::Moving,
        parent: Option<Parent>,
        ignored: &[NodeId],
    ) -> Snap {
        let scene = &gesture.before;
        if gesture.modifiers.ctrl {
            return Snap::default();
        }
        let index = match parent {
            Some(Parent::Node(id)) => scene.items.iter().position(|item| item.node == id),
            _ => None,
        };
        let (frame, siblings) = match index {
            Some(index) => (scene.items.get(index), scene.children(index)),
            None => (None, scene.top_items()),
        };
        let items = siblings.map(|(_, item)| item).chain(frame);
        let corner = |point| self.view.to_page(point);
        let end = self.canvas_size().to_vec2().to_point();
        let visible = Rect::from_points(corner(Point::ZERO), corner(end));
        let others = items
            .filter(|item| !ignored.contains(&item.node))
            .map(SceneItem::bounds)
            .filter(|bounds| bounds.overlaps(visible));
        let others: Vec<_> = others.collect();
        let mut edges = self.ruler_edges(ignored);
        if let Some(frame) = frame {
            let guides = self.guide_edges(frame).into_iter();
            edges
                .iter_mut()
                .zip(guides)
                .for_each(|(all, new)| all.extend(new));
        }
        snap(dragged, &others, &edges, SNAP_REACH / self.view.zoom())
    }
}
