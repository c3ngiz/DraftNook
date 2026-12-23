//! What happens between pressing and releasing the mouse button.

mod blur_ends;
mod cells;
mod connecting;
mod cropping;
mod gradients;
mod ink;
mod inserting;
mod path_editing;
mod pen;
mod rotating;
mod snapping;
mod wiring;

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{
    Color, DocumentKind, LineEnd, Node, NodeId, NodeKind, Op, Parent, Prop, Stroke, Subtree,
    TextContent, TextSizing, Transform,
};
use draftnook_scene::{Scene, SceneItem, Siblings};
use draftnook_vector::Side;

pub use connecting::{Connection, DraggedConnection};
pub use cropping::Crop;
pub(crate) use cropping::add_hidden_part;
pub use gradients::{GradientHandles, StopPlace};
pub(crate) use ink::Inks;
pub use ink::{INK_COLORS, Ink, Stamp};
pub(crate) use path_editing::{PathEdit, with_contours};
pub use path_editing::{PointIndex, SelectedPoints, ShownPath};
pub use pen::Drawing;
pub(crate) use pen::{Pen, fitted};
pub use wiring::Dot;
pub(crate) use wiring::place_connector;

use crate::Editor;
use crate::arrange::{Order, in_page_order};
use crate::board::{board_layer, click_size};
use crate::clipboard::{Copied, copied_ids};
use crate::group::{place, stretch};
use crate::pick::{PickMode, pick};
use crate::resize::{Handle, is_turned, line_between, resize, scaled};
use crate::rulers::DraggedLine;
use crate::scale::scale_by_handle;

/// A shorter movement still counts as a click, in screen pixels.
const DRAG_DISTANCE: f64 = 3.0;
/// How close the pointer must be to an edge to resize, in screen pixels.
const HANDLE_REACH: f64 = 6.0;
/// How close a click must be to a thin line, in screen pixels.
const HIT_REACH: f64 = 4.0;
/// A click with a drawing tool creates a layer of this size.
const CLICK_SIZE: Size = Size::new(100.0, 100.0);

pub const NEW_FILL: Color = Color::hex(0xBDB8AE);
const SECTION_FILL: Color = Color::hex(0xF1EFEA);
/// For new text and lines.
pub(crate) const INK: Color = Color::hex(0x1B1A18);
pub const NEW_STROKE: Stroke = Stroke::border(INK, 1.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Move,
    /// Like `Move`, but the handles scale everything inside too.
    Scale,
    Frame,
    Section,
    Rectangle,
    Ellipse,
    Line,
    Arrow,
    Polygon,
    Star,
    /// Draws a path point by point.
    Pen,
    Pencil,
    /// Fills the areas between the lines of a path.
    Bucket,
    Text,
    Sticky,
    Rounded,
    Diamond,
    Connector,
    Marker,
    Highlighter,
    Stamp,
    Table,
    Code,
    /// Removes lines that were drawn by hand.
    Eraser,
}

impl Tool {
    /// Whether a click selects a layer. All others draw or fill one.
    pub fn selects(self) -> bool {
        matches!(self, Self::Move | Self::Scale)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        shift: false,
        alt: false,
        ctrl: false,
    };
}

/// The state between pressing and releasing. The real document stays as it is until the
/// end, and the canvas shows a changed copy.
#[derive(Debug, Clone)]
pub(crate) struct Gesture {
    action: Action,
    /// The page before the gesture. What the canvas shows changes with every movement.
    before: Arc<Scene>,
    /// Screen coordinates, like `now`.
    start: Point,
    now: Point,
    modifiers: Modifiers,
    /// Whether the pointer has moved far enough to be more than a click.
    moved: bool,
}

#[derive(Debug, Clone)]
enum Action {
    Draw {
        tool: Tool,
        id: NodeId,
    },
    Move(Moving),
    Resize {
        handle: Handle,
    },
    Scale {
        handle: Handle,
    },
    Rotate,
    /// Leads from a layer to a screen of a prototype.
    Connect(connecting::Connecting),
    /// Draws or changes a connector of a board.
    Wire(wiring::Wiring),
    RulerLine(DraggedLine),
    /// Moves the picture behind its frame, or scales it at a corner.
    Crop {
        corner: Option<Handle>,
    },
    Gradient(gradients::Part),
    /// Moves one end of a progressive blur.
    BlurEnd {
        is_end: bool,
    },
    /// Adds a point to the path that is being drawn, or connects it with the start.
    Pen {
        closes: bool,
    },
    /// A freehand line, with its points on the page.
    Pencil {
        points: Vec<Point>,
    },
    /// The lines that the eraser has touched.
    Erase {
        lines: Vec<NodeId>,
    },
    /// Moves the selected points of a path.
    Points {
        pressed: PointIndex,
    },
    CurveHandle {
        point: PointIndex,
        side: Side,
    },
    /// Moves the curve between two points.
    Bend {
        contour: usize,
        index: usize,
        /// Where it was pressed, from 0 to 1.
        t: f64,
    },
    /// Selects the points in a rectangle.
    PointMarquee {
        before: BTreeSet<PointIndex>,
    },
    /// Selects everything in a rectangle.
    Marquee {
        /// What was selected before.
        before: Vec<NodeId>,
    },
}

#[derive(Debug, Clone)]
struct Moving {
    /// What a click selects, so if the pointer does not move.
    click: Option<Vec<NodeId>>,
    /// The selected layers, in page order.
    layers: Vec<NodeId>,
    /// The top left corner around them.
    from: Point,
    /// Created when Alt is pressed for the first time.
    copies: Vec<(NodeId, Copied)>,
}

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

impl Editor {
    /// All points count from the top left corner of the canvas.
    pub fn pointer_down(&mut self, now: Point, modifiers: Modifiers) {
        if self.dev_mode {
            return self.press_in_dev_mode(now, modifiers);
        }
        if self.is_typing() {
            if self.click_text(now, modifiers.shift) || self.click_cell(now) {
                return;
            }
            self.finish_typing();
        }
        if self.cropping.is_some() {
            if let Some(action) = self.press_crop(now) {
                return self.start(action, now, modifiers);
            }
            self.stop_crop();
        }
        if self.path_edit.is_some()
            && self.tool.selects()
            && !self.is_on_ruler(now)
            && let Some(action) = self.press_path(now, modifiers)
        {
            return self.start(action, now, modifiers);
        }
        if let Some(line) = self.ruler_line_at(now).filter(|_| self.is_on_ruler(now)) {
            return self.start(Action::RulerLine(line), now, modifiers);
        }
        if let Some(action) = self.press_gradient(now) {
            return self.start(action, now, modifiers);
        }
        if self.tool == Tool::Bucket {
            return self.pour(now);
        }
        if let Some(action) = self.press_blur_end(now) {
            return self.start(action, now, modifiers);
        }
        if let Some(connecting) = self.press_connection(now) {
            return self.start(Action::Connect(connecting), now, modifiers);
        }
        if let Some(wiring) = self.press_wire(now) {
            return self.start(Action::Wire(wiring), now, modifiers);
        }
        let handle = self.handle_at(now);
        let action = match self.tool {
            Tool::Move if let Some(handle) = handle => Action::Resize { handle },
            Tool::Scale if let Some(handle) = handle => Action::Scale { handle },
            Tool::Move if self.can_rotate_at(now) => Action::Rotate,
            Tool::Move if let Some(line) = self.ruler_line_at(now) => Action::RulerLine(line),
            Tool::Move | Tool::Scale => {
                let mode = if modifiers.ctrl {
                    PickMode::Deepest
                } else {
                    PickMode::Click
                };
                match self.pick(now, mode) {
                    Some(hit) => {
                        let click = self.press(hit, modifiers.shift);
                        self.moving(click)
                    }
                    None => {
                        let before = self.selection.clone();
                        if !modifiers.shift {
                            self.selection.clear();
                        }
                        Action::Marquee { before }
                    }
                }
            }
            Tool::Pen => self.press_pen(now, modifiers),
            Tool::Eraser => Action::Erase { lines: vec![] },
            Tool::Pencil | Tool::Marker | Tool::Highlighter => Action::Pencil {
                points: vec![self.view.to_page(now)],
            },
            tool => Action::Draw {
                tool,
                id: self.source.reserve_id(),
            },
        };
        self.start(action, now, modifiers);
        self.erase(now);
    }

    /// Selects what is under the pointer, so that it can be moved at once. Returns the
    /// selection for the case that this is only a click.
    fn press(&mut self, hit: NodeId, shift: bool) -> Option<Vec<NodeId>> {
        let is_selected = self.selection.contains(&hit);
        match (shift, is_selected) {
            (true, true) => {
                let others = self.selection.iter().copied();
                Some(others.filter(|id| *id != hit).collect())
            }
            (true, false) => {
                self.toggle(hit);
                None
            }
            // All selected layers may be moved, but a click means only this one.
            (false, true) => Some(vec![hit]),
            (false, false) => {
                self.selection = vec![hit];
                None
            }
        }
    }

    /// Selects one level deeper. The two clicks before have already selected something.
    pub fn double_click(&mut self, screen: Point) {
        if self.is_typing() {
            self.select_around(false);
            return;
        }
        if self.path_edit.is_some() && self.tool.selects() && !self.is_dragging() {
            self.toggle_point(screen);
            return;
        }
        let is_editing = self.cropping.is_some() || self.path_edit.is_some();
        if !self.tool.selects() || self.is_dragging() || is_editing {
            return;
        }
        // On a text that is already selected, there is nothing deeper to select.
        let hit = self.pick(screen, PickMode::DoubleClick);
        self.selection = Vec::from_iter(hit);
        if self.dev_mode {
            return;
        }
        if let Some(id) = hit.filter(|id| self.can_crop(*id)) {
            self.start_crop(id);
        }
        if let Some(id) = hit.filter(|id| self.can_edit_path(*id)) {
            self.edit_path(id);
        }
        if let Some(id) = hit
            && let Some(part) = self.part_at(id, screen)
        {
            self.type_into_part(id, part, false);
            self.click_text(screen, false);
            self.stop_text_drag();
        }
    }

    /// While typing, this selects the entire paragraph.
    pub fn triple_click(&mut self) {
        self.select_around(true);
    }

    /// Before a context menu opens: selects the layer there, unless it is part of the
    /// selection already.
    pub fn select_at(&mut self, screen: Point) {
        self.finish_typing();
        let hit = self.pick(screen, PickMode::Click);
        if !hit.is_some_and(|id| self.selection.contains(&id)) {
            self.selection = Vec::from_iter(hit);
        }
    }

    pub(crate) fn pick(&self, screen: Point, mode: PickMode) -> Option<NodeId> {
        let path =
            self.scene()
                .hit_path(self.view.to_page(screen), HIT_REACH / self.view.zoom(), &[]);
        pick(&self.document, &path, mode, &self.selection)
    }

    /// Selects this layer and starts to move it, no matter what lies in front of it.
    pub fn pick_up(&mut self, node: NodeId, now: Point, modifiers: Modifiers) {
        self.finish_typing();
        if self.dev_mode {
            self.selection = vec![node];
            return;
        }
        let click = self.press(node, modifiers.shift);
        let action = self.moving(click);
        self.start(action, now, modifiers);
    }

    fn moving(&self, click: Option<Vec<NodeId>>) -> Action {
        Action::Move(Moving {
            click,
            layers: in_page_order(&self.document, self.page, &self.top_selection()),
            from: self.selection_origin().unwrap_or_default(),
            copies: vec![],
        })
    }

    fn start(&mut self, action: Action, now: Point, modifiers: Modifiers) {
        self.gesture = Some(Gesture {
            action,
            before: Arc::clone(self.scene()),
            start: now,
            now,
            modifiers,
            moved: false,
        });
    }

    /// Also call this when only the modifiers change, because they take effect at once.
    pub fn pointer_move(&mut self, now: Point, modifiers: Modifiers) {
        self.drag_text(now);
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        if (gesture.now, gesture.modifiers) == (now, modifiers) {
            return;
        }
        if let Action::Erase { .. } = gesture.action {
            return self.erase(now);
        }
        gesture.now = now;
        gesture.modifiers = modifiers;
        if let Action::Pencil { points } = &mut gesture.action {
            points.push(self.view.to_page(now));
            return;
        }
        gesture.moved |= now.distance(gesture.start) >= DRAG_DISTANCE;
        if !gesture.moved {
            return;
        }
        if let Action::Marquee { before } = &gesture.action {
            let kept = if modifiers.shift {
                before.clone()
            } else {
                vec![]
            };
            self.select_marquee(kept);
            return;
        }
        if let Action::Pen { closes } = gesture.action {
            self.drag_pen(now, modifiers, closes);
            return;
        }
        if let Action::PointMarquee { before } = &gesture.action {
            let kept = match modifiers.shift {
                true => before.clone(),
                false => BTreeSet::new(),
            };
            if let Some(area) = self.marquee() {
                self.select_points(area, kept);
            }
            return;
        }
        self.prepare_copies();
        let ops = self.preview_insertion();
        let ops = ops.unwrap_or_else(|| self.gesture_ops());
        self.preview(ops);
    }

    /// With Alt, the selection becomes the copies, and the originals stay.
    fn prepare_copies(&mut self) {
        let Some(gesture) = &self.gesture else {
            return;
        };
        let Action::Move(moving) = &gesture.action else {
            return;
        };
        let (alt, mut moving) = (gesture.modifiers.alt, moving.clone());
        if alt && moving.copies.is_empty() {
            moving.copies = self.copy_layers(&moving.layers);
        }
        self.selection = match alt {
            true => copied_ids(&moving.copies),
            false => moving.layers.clone(),
        };
        if let Some(gesture) = &mut self.gesture {
            gesture.action = Action::Move(moving);
        }
    }

    /// Turns the gesture into one undo step.
    pub fn pointer_up(&mut self) {
        self.stop_text_drag();
        let ops = self.gesture_ops();
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        match &gesture.action {
            Action::Gradient(part) => {
                if let Some((_, stop)) = self.drag_gradient(&gesture, *part)
                    && !ops.is_empty()
                    && let Some((_, place)) = &mut self.stop_place
                {
                    place.stop = stop;
                }
                self.commit(ops);
                return;
            }
            Action::Move(moving) if gesture.moved && gesture.modifiers.alt => {
                self.finish_copies(moving.from, ops, &moving.copies);
                return;
            }
            _ => self.commit(ops),
        }
        match gesture.action {
            // One stamp is rarely enough.
            Action::Draw {
                tool: Tool::Stamp, ..
            } => self.selection.clear(),
            Action::Draw { id, tool } => {
                self.selection = vec![id];
                self.tool = Tool::Move;
                if matches!(tool, Tool::Text | Tool::Sticky | Tool::Table | Tool::Code) {
                    self.type_into(id, true);
                }
            }
            Action::Wire(wiring::Wiring::New(id)) if gesture.moved => {
                self.select_new(vec![id]);
            }
            Action::Move(Moving {
                click: Some(click), ..
            }) if !gesture.moved => self.selection = click,
            Action::Pen { closes: true } => self.finish_pen(true),
            Action::Pencil { points } => match self.ink() {
                Some(ink) => self.finish_ink(ink, &points),
                None => self.finish_pencil(&points),
            },
            Action::Bend { contour, index, t } if !gesture.moved => {
                self.add_point(contour, index, t);
            }
            Action::Points { pressed } if !gesture.moved => {
                self.click_point(pressed, gesture.modifiers);
            }
            Action::Move(_)
            | Action::Resize { .. }
            | Action::Scale { .. }
            | Action::Rotate
            | Action::Connect(_)
            | Action::Wire(_)
            | Action::RulerLine(_)
            | Action::Crop { .. }
            | Action::Gradient(_)
            | Action::BlurEnd { .. }
            | Action::Pen { .. }
            | Action::Erase { .. }
            | Action::Points { .. }
            | Action::CurveHandle { .. }
            | Action::Bend { .. }
            | Action::PointMarquee { .. }
            | Action::Marquee { .. } => {}
        }
    }

    /// Stops a gesture without a change. Without a gesture, it goes back one level: from
    /// a tool to Move, and then from a selection to none.
    pub fn cancel(&mut self) {
        if self.is_dragging() {
            self.cancel_gesture();
        } else if self.is_typing() {
            self.finish_typing();
        } else if self.cropping.is_some() {
            self.stop_crop();
        } else if self.pen.is_some() {
            self.finish_pen(false);
        } else if self.path_edit.is_some() {
            self.path_edit = None;
        } else if self.tool != Tool::Move {
            self.tool = Tool::Move;
        } else if self.stop_place().is_some() {
            self.stop_place = None;
        } else {
            self.selection.clear();
        }
    }

    pub(crate) fn cancel_gesture(&mut self) {
        if let Some(gesture) = self.gesture.take() {
            match gesture.action {
                Action::Marquee { before } => self.selection = before,
                Action::Pen { closes: false } => self.undo_pen(),
                Action::PointMarquee { before } => {
                    if let Some(edit) = &mut self.path_edit {
                        edit.selected = before;
                    }
                }
                Action::Move(moving) => self.selection = moving.layers,
                _ => {}
            }
            self.refresh();
        }
    }

    /// The rectangle on the page that is being dragged to select layers.
    pub fn marquee(&self) -> Option<Rect> {
        let gesture = self.gesture.as_ref()?;
        let is_marquee = matches!(
            gesture.action,
            Action::Marquee { .. } | Action::PointMarquee { .. }
        );
        (is_marquee && gesture.moved).then(|| {
            let corner = |screen| self.view.to_page(screen);
            Rect::from_points(corner(gesture.start), corner(gesture.now))
        })
    }

    /// Selects what the marquee touches, in addition to `kept`. The marquee has to
    /// surround a frame on the page to select it, or else it selects what is inside.
    fn select_marquee(&mut self, kept: Vec<NodeId>) {
        let Some(area) = self.marquee() else {
            return;
        };
        let mut found = vec![];
        self.touched(self.scene().top_items(), area, &mut found);
        self.selection = kept;
        for id in found {
            self.add_to_selection(id);
        }
    }

    fn touched(&self, items: Siblings, area: Rect, found: &mut Vec<NodeId>) {
        for (index, item) in items.filter(|(_, item)| !item.locked) {
            let node = self.document.node(item.node);
            if node.is_some_and(|node| node.kind == NodeKind::Section) {
                match area.union(item.bounds()) == area {
                    true => found.push(item.node),
                    false => self.touched(self.scene().children(index), area, found),
                }
                continue;
            }
            let is_frame = node.is_some_and(|node| matches!(node.kind, NodeKind::Frame { .. }))
                && self.document.instance(item.node).is_none();
            if !is_frame {
                found.extend(item.touches(area).then_some(item.node));
            } else if area.union(item.bounds()) == area {
                found.push(item.node);
            } else if item.touches(area) || !item.clip {
                let children = self.scene().children(index).map(|(_, child)| child);
                let touched = children.filter(|child| !child.locked && child.touches(area));
                found.extend(touched.map(|child| child.node));
            }
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.gesture.is_some()
    }

    /// The change that the gesture would make if it ended now.
    fn gesture_ops(&self) -> Vec<Op> {
        let Some(gesture) = &self.gesture else {
            return vec![];
        };
        match &gesture.action {
            Action::Draw { tool, id } => self.draw(gesture, *tool, *id),
            Action::Gradient(part)
                if gesture.moved || matches!(part, gradients::Part::New { .. }) =>
            {
                let change = self.drag_gradient(gesture, *part);
                change.map(|(op, _)| op).into_iter().collect()
            }
            Action::Erase { lines } => {
                let lines = lines.iter();
                lines.map(|id| Op::Remove { node: *id }).collect()
            }
            _ if !gesture.moved => vec![],
            Action::BlurEnd { is_end } => self.drag_blur_end(gesture, *is_end).unwrap_or_default(),
            Action::Marquee { .. }
            | Action::PointMarquee { .. }
            | Action::Pen { .. }
            | Action::Pencil { .. }
            | Action::Gradient(_) => vec![],
            Action::Move(moving) => {
                let distance = self.move_snap(gesture, moving).offset;
                self.drag_layers(gesture, moving, distance)
            }
            Action::Resize { handle } => self.resize(gesture, *handle).unwrap_or_default(),
            Action::Scale { handle } => self.drag_scale(gesture, *handle).unwrap_or_default(),
            Action::RulerLine(line) => self.drag_ruler_line(*line, gesture.now),
            Action::Rotate => self.rotate(gesture).unwrap_or_default(),
            Action::Connect(connecting) => self.drag_connection(gesture, *connecting),
            Action::Wire(wiring) => self.drag_wire(gesture, *wiring),
            Action::CurveHandle { point, side } => {
                self.drag_handle(gesture, *point, *side).unwrap_or_default()
            }
            Action::Bend { contour, index, t } => {
                let ops = self.drag_curve(gesture, *contour, *index, *t);
                ops.unwrap_or_default()
            }
            Action::Points { pressed } => self.drag_points(gesture, *pressed).unwrap_or_default(),
            Action::Crop { corner } => self.drag_crop(gesture, *corner).unwrap_or_default(),
        }
    }

    /// The box around everything selected.
    /// Nothing while its points are being edited.
    pub fn selection_box(&self) -> Option<SelectionBox> {
        if self.path_edit.is_some() {
            return None;
        }
        self.box_in(self.scene())
    }

    fn box_in(&self, scene: &Scene) -> Option<SelectionBox> {
        let items = self.selection.iter().filter_map(|id| scene.item(*id));
        let items: Vec<_> = items.collect();
        if let [item] = items[..] {
            return Some(SelectionBox {
                transform: item.transform,
                size: item.size,
                is_line: self.is_line(item.node),
                // Its two ends are moved in another way, see `connector_ends`.
                is_locked: item.locked || self.is_connector(item.node),
            });
        }
        let bounds = items.iter().map(|item| item.bounds());
        let bounds = bounds.reduce(|all, item| all.union(item))?;
        Some(SelectionBox {
            transform: Affine::translate(bounds.origin().to_vec2()),
            size: bounds.size(),
            is_line: false,
            is_locked: items.iter().any(|item| item.locked),
        })
    }

    fn handle_at(&self, screen: Point) -> Option<Handle> {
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

    fn is_line(&self, id: NodeId) -> bool {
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
        let direction = Point::new(handle.x.into(), handle.y.into());
        Some(transform * direction - transform * Point::ZERO)
    }

    fn resize(&self, gesture: &Gesture, handle: Handle) -> Option<Vec<Op>> {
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
            let mut distance = to_layer * distance.to_point() - to_layer * Point::ZERO;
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

    fn drag_scale(&self, gesture: &Gesture, handle: Handle) -> Option<Vec<Op>> {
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

    /// Moves the layers or their copies, and puts them into the frame under the pointer.
    fn drag_layers(&self, gesture: &Gesture, moving: &Moving, distance: Vec2) -> Vec<Op> {
        let target = match self.insertion(gesture, moving) {
            Some(insertion) => Some((insertion.parent, insertion.index)),
            None => self.new_container(gesture, moving).map(|parent| {
                let children = self.document.children(parent);
                (parent, children.map_or(0, <[_]>::len))
            }),
        };
        let ops = match target {
            _ if gesture.modifiers.alt => self.insert_copies(&moving.copies, target, distance),
            Some((parent, index)) => self.move_into(&moving.layers, parent, index, distance),
            None => self.move_layers_by(&moving.layers, distance),
        };
        self.with_cells(gesture, moving, ops)
    }

    /// Where a drag puts the selection. `None` if it ends in the frame where it started.
    fn new_container(&self, gesture: &Gesture, moving: &Moving) -> Option<Parent> {
        let target = self.container(gesture, moving, gesture.now);
        let start = match self.layout_of(moving) {
            Some(layout) => layout,
            None => self.container(gesture, moving, gesture.start),
        };
        let is_old = |id: &NodeId| {
            let node = self.document.node(*id);
            node.is_some_and(|node| node.parent == target)
        };
        (target != start && !moving.layers.iter().all(is_old)).then_some(target)
    }

    fn container(&self, gesture: &Gesture, moving: &Moving, screen: Point) -> Parent {
        let page = self.view.to_page(screen);
        let mut layers = moving
            .layers
            .iter()
            .filter_map(|id| self.document.node(*id));
        let has_section = layers.any(|node| node.kind == NodeKind::Section);
        let target = self.container_at(&gesture.before, page, &moving.layers, has_section);
        // Inside of an auto layout, a drag goes past the other layers and not into them.
        match (self.layout_of(moving), target) {
            (Some(Parent::Node(layout)), Parent::Node(id)) if self.is_inside(id, &[layout]) => {
                Parent::Node(layout)
            }
            _ => target,
        }
    }

    /// The auto layout from which the layers are taken.
    fn layout_of(&self, moving: &Moving) -> Option<Parent> {
        let node = self.document.node(*moving.layers.first()?)?;
        self.document.layout_around(node).map(|_| node.parent)
    }

    /// The frame that would receive the layers if the current drag ended now.
    pub fn drop_target(&self) -> Option<&SceneItem> {
        let gesture = self.gesture.as_ref()?;
        let Action::Move(moving) = &gesture.action else {
            return None;
        };
        if !gesture.moved {
            return None;
        }
        match self.new_container(gesture, moving)? {
            Parent::Page(_) => None,
            Parent::Node(id) => self.scene().item(id),
        }
    }

    /// The selection without layers whose parent is selected too, because everything
    /// that happens to the parent already includes them.
    pub(crate) fn top_selection(&self) -> Vec<NodeId> {
        let ids = self.selection.iter().copied();
        ids.filter(|id| !self.is_inside(*id, &self.selection))
            .collect()
    }

    /// Moves the selection by a distance on the page, for example with the arrow keys.
    /// Inside of an auto layout, this changes the order.
    pub fn nudge(&mut self, distance: Vec2) {
        if self.is_dragging() {
            return;
        }
        if self.path_edit.is_some() {
            let ops = self.move_points(distance).unwrap_or_default();
            self.commit(ops);
        } else if let Some(ops) = self.nudge_cells(distance) {
            self.commit(ops);
        } else if let Some(direction) = self.along_layout(distance) {
            match direction {
                Ordering::Greater => self.reorder(Order::Forward),
                Ordering::Less => self.reorder(Order::Backward),
                Ordering::Equal => {}
            }
        } else {
            let ops = self.move_layers_by(&self.top_selection(), distance);
            self.commit(ops);
        }
    }

    pub(crate) fn move_layers_by(&self, nodes: &[NodeId], distance: Vec2) -> Vec<Op> {
        if distance == Vec2::ZERO {
            return vec![];
        }
        let moved = nodes.iter().filter_map(|id| {
            let id = *id;
            let node = self.document.node(id)?;
            // Inside a rotated parent, "right on the page" is another direction.
            let to_parent = self.document.to_page(node.parent).inverse();
            let distance = to_parent * distance.to_point() - to_parent * Point::ZERO;
            let transform = Transform {
                position: node.transform.position + distance,
                ..node.transform
            };
            Some(Op::Set {
                node: id,
                prop: Prop::Transform(transform),
            })
        });
        moved.collect()
    }

    /// Whole numbers, because edges between two pixels look blurred.
    pub(crate) fn page_point(&self, screen: Point) -> Point {
        self.to_pixel(self.view.to_page(screen))
    }

    pub(crate) fn to_pixel(&self, point: Point) -> Point {
        match self.snaps_to_pixels {
            true => point.round(),
            false => point,
        }
    }

    fn draw(&self, gesture: &Gesture, tool: Tool, id: NodeId) -> Vec<Op> {
        if tool == Tool::Stamp {
            return self.draw_stamp(gesture, id);
        }
        let start = match gesture.moved {
            true => self.snap_point(gesture, gesture.start).0,
            false => self.page_point(gesture.start),
        };
        let end = self.draw_snap(gesture).0;
        let is_board = self.document.kind() == DocumentKind::Board;
        let rect = if gesture.moved {
            let distance = end - start;
            drawn_rect(start, distance, gesture.modifiers)
        } else if tool == Tool::Text {
            // The first line is centered on the pointer.
            let half = 0.6 * self.new_text_size();
            Rect::from_origin_size(start - Vec2::new(0.0, half.round()), Size::ZERO)
        } else if let Some(size) = click_size(tool).filter(|_| is_board) {
            Rect::from_center_size(start, size)
        } else {
            Rect::from_origin_size(start, CLICK_SIZE)
        };
        let is_section = tool == Tool::Section;
        let parent = self.container_at(&gesture.before, start, &[], is_section);
        let node = is_board.then(|| board_layer(tool, parent, rect)).flatten();
        let mut node = node.unwrap_or_else(|| new_layer(tool, parent, rect));
        if let NodeKind::Text(content) = &mut node.kind {
            content.size = self.new_text_size();
        }
        if let NodeKind::Line { .. } = node.kind {
            let end = if gesture.moved {
                end
            } else {
                start + Vec2::new(CLICK_SIZE.width, 0.0)
            };
            (node.transform, node.size) = line_between(start, end, gesture.modifiers);
        }
        if is_section {
            return self.draw_section(id, node, rect);
        }
        Vec::from_iter(self.insert(id, node))
    }

    /// The new section goes behind everything and takes in what it surrounds.
    fn draw_section(&self, id: NodeId, section: Node, area: Rect) -> Vec<Op> {
        let parent = section.parent;
        let into_section = Affine::translate(-area.origin().to_vec2());
        let mut ops = vec![self.insert_at(Subtree::single(id, section), parent, 0)];
        let siblings = self.document.children(parent).unwrap_or_default();
        let inside = siblings.iter().filter(|sibling| {
            let item = self.scene().item(**sibling);
            item.is_some_and(|item| !item.locked && area.union(item.bounds()) == area)
        });
        for (index, node) in inside.enumerate() {
            ops.push(Op::Move {
                node: *node,
                parent: Parent::Node(id),
                index,
            });
            ops.extend(self.moved_to(*node, into_section));
        }
        ops
    }

    /// Sections cannot lie in frames, so they go to the parent around them.
    pub(crate) fn allowed_parent(&self, mut parent: Parent, is_section: bool) -> Parent {
        while is_section
            && let Parent::Node(id) = parent
            && let Some(node) = self.document.node(id)
            && node.kind != NodeKind::Section
        {
            parent = node.parent;
        }
        parent
    }

    /// The deepest frame or section at this point of the page, or else the page itself.
    pub(crate) fn container_at(
        &self,
        scene: &Scene,
        page: Point,
        ignored: &[NodeId],
        is_for_section: bool,
    ) -> Parent {
        let path = scene.hit_path(page, 0.0, ignored);
        let frame = path.into_iter().rev().find(|id| {
            let node = self.document.node(*id);
            node.is_some_and(|node| matches!(node.kind, NodeKind::Frame { .. } | NodeKind::Section))
                && self.document.origin(*id).is_none()
        });
        let parent = frame.map_or(Parent::Page(self.page), Parent::Node);
        self.allowed_parent(parent, is_for_section)
    }

    /// Inserts a layer in front of the others in its parent. Its transform is given for
    /// the page.
    pub(super) fn insert(&self, id: NodeId, node: Node) -> Option<Op> {
        let parent = node.parent;
        let index = self.document.children(parent)?.len();
        Some(self.insert_at(Subtree::single(id, node), parent, index))
    }

    /// Creates a frame of this size in the middle of the canvas.
    pub fn add_frame(&mut self, name: &str, size: Size) {
        let center = self.page_point(self.canvas_size().to_rect().center());
        let rect = Rect::from_center_size(center, size);
        let rect = rect.with_origin(rect.origin().round());
        let id = self.source.reserve_id();
        let node = Node::frame(Parent::Page(self.page), name, rect);
        self.commit(Vec::from_iter(self.insert(id, node)));
        self.selection = vec![id];
        self.tool = Tool::Move;
    }
}

fn new_layer(tool: Tool, parent: Parent, rect: Rect) -> Node {
    match tool {
        Tool::Frame => Node::frame(parent, "Frame", rect),
        Tool::Section => Node::shape(parent, "Section", rect, SECTION_FILL, NodeKind::Section),
        Tool::Ellipse => Node::shape(parent, "Ellipse", rect, NEW_FILL, NodeKind::FULL_ELLIPSE),
        Tool::Polygon => {
            let kind = NodeKind::Polygon { points: 3 };
            Node::shape(parent, "Polygon", rect, NEW_FILL, kind)
        }
        Tool::Star => {
            let kind = NodeKind::Star {
                points: 5,
                inner_ratio: 0.4,
            };
            Node::shape(parent, "Star", rect, NEW_FILL, kind)
        }
        Tool::Text => {
            let content = TextContent {
                sizing: match rect.width() {
                    0.0 => TextSizing::AutoWidth,
                    _ => TextSizing::AutoHeight,
                },
                ..TextContent::new("")
            };
            new_text(parent, rect, content)
        }
        Tool::Line => new_line(parent, "Line", LineEnd::Plain),
        Tool::Arrow => new_line(parent, "Arrow", LineEnd::Arrow),
        _ => Node::rectangle(parent, "Rectangle", rect, NEW_FILL),
    }
}

pub(crate) fn new_text(parent: Parent, rect: Rect, content: TextContent) -> Node {
    Node::shape(parent, "Text", rect, INK, NodeKind::Text(content))
}

fn new_line(parent: Parent, name: &str, end: LineEnd) -> Node {
    let start = LineEnd::Plain;
    Node {
        strokes: vec![NEW_STROKE],
        ..Node::new(parent, name, Rect::ZERO, NodeKind::Line { start, end })
    }
}

/// Shift draws a square, and Alt draws from the center.
fn drawn_rect(start: Point, mut distance: Vec2, modifiers: Modifiers) -> Rect {
    if modifiers.shift {
        let side = distance.x.abs().max(distance.y.abs());
        distance = Vec2::new(side.copysign(distance.x), side.copysign(distance.y));
    }
    let opposite = if modifiers.alt {
        start - distance
    } else {
        start
    };
    // This also sorts the corners, so drawing works in all directions.
    Rect::from_points(opposite, start + distance)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::Document;

    const NONE: Modifiers = Modifiers::NONE;
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ..NONE
    };
    const ALT: Modifiers = Modifiers { alt: true, ..NONE };

    pub fn drag(editor: &mut Editor, from: (f64, f64), to: (f64, f64), modifiers: Modifiers) {
        editor.pointer_down(from.into(), modifiers);
        editor.pointer_move(to.into(), modifiers);
        editor.pointer_up();
    }

    fn bounds(editor: &Editor) -> Vec<Rect> {
        let items = editor.scene().items.iter();
        items.map(|item| item.bounds()).collect()
    }

    /// An empty page at 100%, where screen and page coordinates are equal.
    fn empty() -> Editor {
        Editor::new(Document::new())
    }

    #[test]
    fn draws_in_every_direction() {
        for (from, to) in [
            ((10.0, 20.0), (40.0, 60.0)),
            ((40.0, 20.0), (10.0, 60.0)),
            ((10.0, 60.0), (40.0, 20.0)),
            ((40.0, 60.0), (10.0, 20.0)),
        ] {
            let mut editor = empty();
            editor.tool = Tool::Rectangle;
            drag(&mut editor, from, to, NONE);
            assert_eq!(bounds(&editor), [Rect::new(10.0, 20.0, 40.0, 60.0)]);
            assert_eq!(editor.tool, Tool::Move);
            assert_eq!(editor.selection.len(), 1);
            editor.run(Command::Undo);
            assert!(!editor.is_enabled(Command::Undo), "one gesture is one step");
            assert!(bounds(&editor).is_empty());
        }
    }

    #[test]
    fn shift_draws_a_square_and_alt_from_the_center() {
        let start = Point::new(100.0, 100.0);
        let distance = Vec2::new(-30.0, 20.0);
        let both = Modifiers {
            shift: true,
            alt: true,
            ..NONE
        };
        for (modifiers, expected) in [
            (SHIFT, Rect::new(70.0, 100.0, 100.0, 130.0)),
            (ALT, Rect::new(70.0, 80.0, 130.0, 120.0)),
            (both, Rect::new(70.0, 70.0, 130.0, 130.0)),
        ] {
            assert_eq!(drawn_rect(start, distance, modifiers), expected);
        }
    }

    #[test]
    fn a_click_creates_a_layer_of_default_size() {
        let mut editor = empty();
        editor.tool = Tool::Rectangle;
        drag(&mut editor, (10.2, 20.4), (11.0, 21.0), NONE);
        assert_eq!(bounds(&editor), [Rect::new(10.0, 20.0, 110.0, 120.0)]);
    }

    /// A layer from (0, 0) to (100, 100), at this zoom.
    fn one_layer(zoom: f64) -> Editor {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        document.add_node(Node::rectangle(page, "Rectangle", rect, Color::hex(0)));
        let mut editor = Editor::new(document);
        editor.view = editor.view.zoom_at(Point::ZERO, zoom);
        editor
    }

    #[test]
    fn a_drag_moves_by_the_same_distance_on_the_screen() {
        for zoom in [0.5, 1.0, 4.0] {
            let mut editor = one_layer(zoom);
            drag(&mut editor, (20.0, 20.0), (60.0, 0.0), NONE);
            let origin = bounds(&editor)[0].origin();
            assert_eq!(origin, Point::new(40.0 / zoom, -20.0 / zoom));
            editor.run(Command::Undo);
            assert_eq!(bounds(&editor)[0].origin(), Point::ZERO);
            assert!(!editor.is_enabled(Command::Undo));
        }
    }

    #[test]
    fn layers_end_at_whole_pixels_unless_that_is_off() {
        let mut editor = one_layer(1.0);
        let id = editor.scene().items[0].node;
        let place = Prop::Transform(Transform::at((10.4, 20.6).into()));
        editor.commit(vec![Op::Set {
            node: id,
            prop: place,
        }]);
        drag(&mut editor, (50.0, 50.0), (60.0, 60.0), NONE);
        assert_eq!(bounds(&editor)[0].origin(), Point::new(20.0, 31.0));
        // The other direction stays as it was.
        editor.run(Command::Undo);
        drag(&mut editor, (50.0, 50.0), (60.0, 52.0), SHIFT);
        let origin = bounds(&editor)[0].origin();
        assert!(origin.distance((20.0, 20.6).into()) < 1e-9);
        editor.run(Command::Undo);
        drag(&mut editor, (110.4, 120.6), (130.0, 130.0), NONE);
        let Rect { x1, y1, .. } = bounds(&editor)[0];
        assert_eq!((x1, y1), (130.0, 130.0));

        editor.run(Command::TogglePixels);
        editor.run(Command::Undo);
        drag(&mut editor, (50.0, 50.0), (60.5, 60.0), NONE);
        let origin = bounds(&editor)[0].origin();
        assert!(origin.distance((20.9, 30.6).into()) < 1e-9);
    }

    #[test]
    fn shift_locks_the_axis_and_small_movements_are_clicks() {
        let mut editor = one_layer(1.0);
        drag(&mut editor, (20.0, 20.0), (60.0, 30.0), SHIFT);
        assert_eq!(bounds(&editor)[0].origin(), Point::new(40.0, 0.0));

        let mut editor = one_layer(1.0);
        drag(&mut editor, (20.0, 20.0), (22.0, 20.0), NONE);
        assert!(!editor.is_enabled(Command::Undo));
        assert_eq!(editor.selection.len(), 1);
    }

    #[test]
    fn moving_inside_a_rotated_parent_follows_the_pointer() {
        let mut editor = one_layer(1.0);
        let outer = editor.scene().items[0].node;
        let rect = Rect::new(20.0, 20.0, 40.0, 40.0);
        let inner = Node::rectangle(Parent::Node(outer), "Inner", rect, Color::hex(0));
        let inner = editor.source.add_node(inner).unwrap();
        let turned = Transform {
            rotation: 90.0,
            ..Transform::at(Point::ZERO)
        };
        editor.commit(vec![Op::Set {
            node: outer,
            prop: Prop::Transform(turned),
        }]);
        editor.selection = vec![inner];
        let before = bounds(&editor)[1];
        editor.nudge(Vec2::new(10.0, 0.0));
        let moved = bounds(&editor)[1].origin() - before.origin();
        assert!((moved - Vec2::new(10.0, 0.0)).hypot() < 1e-9, "{moved:?}");
    }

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
    fn new_layers_belong_to_the_frame_where_they_start() {
        let mut editor = empty();
        editor.add_frame("Frame", Size::new(200.0, 100.0));
        let frame = editor.selection[0];
        // The frame reaches from (-100, -50) to (100, 50), because the canvas has no size.
        for (from, to, expected) in [
            ((0.0, 0.0), (20.0, 20.0), Parent::Node(frame)),
            ((90.0, 0.0), (300.0, 20.0), Parent::Node(frame)),
            ((110.0, 0.0), (50.0, 20.0), Parent::Page(editor.page)),
        ] {
            editor.tool = Tool::Rectangle;
            drag(&mut editor, from, to, NONE);
            let id = editor.selection[0];
            assert_eq!(editor.document.node(id).unwrap().parent, expected);
            let bounds = editor.scene().item(id).unwrap().bounds();
            assert_eq!(bounds, Rect::from_points(from, to));
        }
    }

    #[test]
    fn a_new_section_takes_in_what_it_surrounds() {
        let mut editor = one_layer(1.0);
        let layer = editor.scene().items[0].node;
        let old = bounds(&editor)[0];
        let before = editor.document.clone();
        editor.run(Command::SectionTool);
        drag(&mut editor, (-20.0, -30.0), (300.0, 300.0), NONE);
        let section = editor.selection[0];
        let parent = |editor: &Editor, id| editor.document.node(id).unwrap().parent;
        assert_eq!(parent(&editor, layer), Parent::Node(section));
        assert_eq!(editor.scene().item(layer).unwrap().bounds(), old);

        // Its content moves with it, and it never goes into a frame.
        editor.commit(vec![Op::Set {
            node: section,
            prop: Prop::Transform(Transform::at((100.0, 100.0).into())),
        }]);
        let moved = editor.scene().item(layer).unwrap().bounds();
        assert_eq!(moved, old + Vec2::new(120.0, 130.0));
        let page = Parent::Page(editor.page);
        let frame = Node::frame(page, "Frame", Rect::new(500.0, 0.0, 900.0, 400.0));
        let frame = editor.source.add_node(frame).unwrap();
        editor.refresh();
        editor.run(Command::SectionTool);
        drag(&mut editor, (600.0, 50.0), (700.0, 100.0), NONE);
        assert_eq!(parent(&editor, editor.selection[0]), page);
        assert_eq!(parent(&editor, frame), page);
        editor.run(Command::Undo);
        editor.source.apply(Op::Remove { node: frame }).unwrap();
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert_eq!(editor.document.node(layer), before.node(layer));
    }

    #[test]
    fn dragging_into_a_rotated_frame_keeps_the_place_on_the_screen() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Frame", Rect::new(200.0, 0.0, 400.0, 200.0));
        frame.transform.rotation = 30.0;
        let frame = document.add_node(frame).unwrap();
        let mut add = |rect| {
            let node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
            document.add_node(node).unwrap()
        };
        let layer = add(Rect::new(0.0, 80.0, 40.0, 120.0));
        add(Rect::new(0.0, 0.0, 10.0, 10.0));
        let before = document.clone();
        let mut editor = Editor::new(document);

        editor.pointer_down((20.0, 100.0).into(), NONE);
        editor.pointer_move((320.0, 100.0).into(), NONE);
        assert_eq!(editor.drop_target().map(|item| item.node), Some(frame));
        editor.pointer_up();
        let node = editor.document.node(layer).unwrap();
        assert_eq!(node.parent, Parent::Node(frame));
        assert_eq!(node.transform.rotation, -30.0);
        let bounds = editor.scene().item(layer).unwrap().bounds();
        let expected = Rect::new(300.0, 80.0, 340.0, 120.0);
        assert!(bounds.origin().distance(expected.origin()) < 1e-6);

        // Dragging it back out must also find the page again.
        drag(
            &mut editor,
            (320.0, 100.0),
            (20.0, 100.0),
            Modifiers { ctrl: true, ..NONE },
        );
        assert_eq!(editor.document.node(layer).unwrap().parent, page);
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert_eq!(editor.document, before);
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

    #[test]
    fn cancel_goes_back_one_level_at_a_time() {
        let mut editor = empty();
        editor.tool = Tool::Rectangle;
        editor.pointer_down((10.0, 10.0).into(), NONE);
        editor.pointer_move((50.0, 50.0).into(), NONE);
        assert_eq!(bounds(&editor).len(), 1, "the preview is visible");
        editor.cancel();
        editor.pointer_up();
        assert!(bounds(&editor).is_empty());
        assert!(!editor.is_enabled(Command::Undo));
        assert_eq!(editor.tool, Tool::Rectangle);
        editor.cancel();
        assert_eq!(editor.tool, Tool::Move);
    }
}
