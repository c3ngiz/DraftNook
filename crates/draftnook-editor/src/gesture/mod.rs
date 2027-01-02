//! What happens between pressing and releasing the mouse button.

mod blur_ends;
mod cells;
mod connecting;
mod cropping;
mod drawing;
mod gradients;
mod handles;
mod ink;
mod inserting;
mod moving;
mod path_editing;
mod pen;
mod resizing;
mod rotating;
mod selecting;
mod snapping;
mod wiring;

use std::collections::BTreeSet;
use std::sync::Arc;

use draftnook_doc::kurbo::Point;
use draftnook_doc::{Color, Direction, NodeId, NodeKind, Op, Parent, Stroke};
use draftnook_scene::Scene;
use draftnook_vector::Side;

use crate::layout::resize::Handle;

pub use connecting::{Connection, DraggedConnection};
pub use cropping::Crop;
pub(crate) use cropping::add_hidden_part;
pub(crate) use drawing::new_text;
pub use gradients::{GradientHandles, StopPlace};
pub use handles::{CornerHandle, GapHandle, LayoutHandles, PaddingHandle};
pub(crate) use ink::Inks;
pub use ink::{INK_COLORS, Ink, Stamp};
pub(crate) use path_editing::{PathEdit, with_contours};
pub use path_editing::{PointIndex, SelectedPoints, ShownPath};
pub use pen::Drawing;
pub(crate) use pen::{Pen, fitted, placed};
pub use resizing::SelectionBox;
pub use wiring::Dot;
pub(crate) use wiring::place_connector;

use crate::Editor;
use crate::canvas::pick::PickMode;
use crate::canvas::rulers::DraggedLine;
use crate::clipboard::Copied;

/// A shorter movement still counts as a click, in screen pixels.
const DRAG_DISTANCE: f64 = 3.0;
/// With Alt, a shorter drag makes no copy. It would lie almost on its original, where nobody
/// sees it.
const COPY_DISTANCE: f64 = 8.0;
/// How close the pointer must be to an edge to resize, in screen pixels.
const HANDLE_REACH: f64 = 6.0;
/// How close a click must be to a thin line, in screen pixels.
const HIT_REACH: f64 = 4.0;
pub const NEW_FILL: Color = Color::hex(0xBDB8AE);
/// For new text and lines.
pub(crate) const INK: Color = Color::hex(0x1B1A18);
pub const NEW_STROKE: Stroke = Stroke::border(INK, 1.0);
pub const SECTION_FILL: Color = Color::hex(0xF1EFEA);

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
    pub space: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        shift: false,
        alt: false,
        ctrl: false,
        space: false,
    };
}

/// The state between pressing and releasing. The real document stays as it is until the
/// end, and the canvas shows a changed copy.
#[derive(Debug, Clone)]
pub(crate) struct Gesture {
    action: Action,
    /// The page before the gesture. What the canvas shows changes with every movement.
    pub(crate) before: Arc<Scene>,
    /// Stable source for the renderer if the moving layer changes paint order.
    pub(crate) split: Option<(usize, Arc<Scene>)>,
    /// Screen coordinates, like `now`.
    start: Point,
    /// Reproject the press when the page moves under a held layer.
    start_view: crate::View,
    prev_now: Point,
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
    /// Adjusts corner radii on canvas (`Alt` edits only `corner`).
    CornerRadius {
        node: NodeId,
        corner: usize,
        initial: [f64; 4],
    },
    /// Adjusts auto-layout padding on canvas (`Alt` opposite pair, `Shift` all 4).
    Padding {
        node: NodeId,
        side: usize,
        initial: [f64; 4],
    },
    /// Adjusts auto-layout item gap on canvas.
    Gap {
        node: NodeId,
        index: usize,
        initial: f64,
        direction: Direction,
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

impl Gesture {
    pub(crate) fn resizes_layer(&self) -> bool {
        matches!(self.action, Action::Resize { .. } | Action::Scale { .. })
    }

    pub(crate) fn moves_layer(&self, id: NodeId) -> bool {
        matches!(&self.action, Action::Move(moving) if moving.layers == [id] && !self.modifiers.alt)
    }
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
            Tool::Move | Tool::Scale if let Some(corner) = self.press_corner_radius(now) => corner,
            Tool::Move | Tool::Scale if let Some(layout) = self.press_layout_handle(now) => layout,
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
        // A deep click can still select the path for editing. A canvas drag
        // moves its icon frame, preserving the path's local position.
        let mut layers = self.ordered_selection();
        let mut from = self.selection_origin().unwrap_or_default();
        if let [id] = layers.as_mut_slice()
            && let Some(parent) = self.document.node(*id).and_then(|n| n.parent.node())
            && crate::canvas::pick::is_icon(&self.document, parent)
            && let Some(frame) = self.scene().item(parent)
        {
            *id = parent;
            from = frame.bounds().origin();
        }
        Action::Move(Moving {
            click,
            layers,
            from,
            copies: vec![],
        })
    }

    fn start(&mut self, action: Action, now: Point, modifiers: Modifiers) {
        self.gesture = Some(Gesture {
            action,
            before: Arc::clone(self.scene()),
            split: None,
            start: now,
            start_view: self.view,
            prev_now: now,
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
        if matches!(gesture.action, Action::Move(_)) && gesture.start_view != self.view {
            let anchor = gesture.start_view.to_page(gesture.start);
            gesture.start = self.view.to_screen(anchor);
            gesture.start_view = self.view;
        } else if (gesture.now, gesture.modifiers) == (now, modifiers) {
            return;
        }
        if let Action::Erase { .. } = gesture.action {
            return self.erase(now);
        }
        let step = now - gesture.prev_now;
        gesture.prev_now = now;
        gesture.now = now;
        gesture.modifiers = modifiers;
        if modifiers.space
            && matches!(
                gesture.action,
                Action::Draw { .. } | Action::Marquee { .. } | Action::PointMarquee { .. }
            )
        {
            gesture.start += step;
        }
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
            self.select_marquee(kept, modifiers.ctrl);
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
        let ignore_constraints =
            matches!(gesture.action, Action::Resize { .. }) && gesture.modifiers.ctrl;
        self.prepare_copies();
        let ops = self.preview_insertion();
        let ops = ops.unwrap_or_else(|| self.gesture_ops());
        self.preview_with(ops, ignore_constraints);
    }

    /// Turns the gesture into one undo step.
    pub fn pointer_up(&mut self) {
        self.stop_text_drag();
        let ops = self.gesture_ops();
        let makes_copies = self.dragged().is_some_and(|(.., copies)| copies);
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        let ignore_constraints =
            matches!(gesture.action, Action::Resize { .. }) && gesture.modifiers.ctrl;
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
            Action::Move(moving) if makes_copies => {
                self.finish_copies(moving.from, ops, &moving.copies);
                return;
            }
            _ => self.change_with(ops, false, ignore_constraints),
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
            | Action::Marquee { .. }
            | Action::CornerRadius { .. }
            | Action::Padding { .. }
            | Action::Gap { .. } => {}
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
            Action::CornerRadius {
                node,
                corner,
                initial,
            } => self
                .drag_corner_radius(gesture, *node, *corner, *initial)
                .unwrap_or_default(),
            Action::Padding {
                node,
                side,
                initial,
            } => self
                .drag_padding(gesture, *node, *side, *initial)
                .unwrap_or_default(),
            Action::Gap {
                node,
                initial,
                direction,
                ..
            } => self
                .drag_gap(gesture, *node, *initial, *direction)
                .unwrap_or_default(),
        }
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
        self.container_matching(scene, page, ignored, is_for_section, |_| true)
    }

    pub(super) fn container_matching(
        &self,
        scene: &Scene,
        page: Point,
        ignored: &[NodeId],
        is_for_section: bool,
        accepts: impl Fn(NodeId) -> bool,
    ) -> Parent {
        let path = scene.hit_path(page, 0.0, ignored);
        let frame = path.into_iter().rev().find(|id| {
            let node = self.document.node(*id);
            !crate::canvas::pick::is_icon(&self.document, *id)
                && node.is_some_and(|node| {
                    matches!(node.kind, NodeKind::Frame { .. } | NodeKind::Section)
                })
                && self.document.origin(*id).is_none()
                && accepts(*id)
        });
        let parent = frame.map_or(Parent::Page(self.page), Parent::Node);
        self.allowed_parent(parent, is_for_section)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Document, Node};

    pub const NONE: Modifiers = Modifiers::NONE;
    pub const SHIFT: Modifiers = Modifiers {
        shift: true,
        ..NONE
    };
    pub const ALT: Modifiers = Modifiers { alt: true, ..NONE };

    pub fn drag(editor: &mut Editor, from: (f64, f64), to: (f64, f64), modifiers: Modifiers) {
        editor.pointer_down(from.into(), modifiers);
        editor.pointer_move(to.into(), modifiers);
        editor.pointer_up();
    }

    pub fn bounds(editor: &Editor) -> Vec<Rect> {
        let items = editor.scene().items.iter();
        items.map(|item| item.bounds()).collect()
    }

    /// An empty page at 100%, where screen and page coordinates are equal.
    pub fn empty() -> Editor {
        Editor::new(Document::new())
    }

    /// A layer from (0, 0) to (100, 100), at this zoom.
    pub fn one_layer(zoom: f64) -> Editor {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        document.add_node(Node::rectangle(page, "Rectangle", rect, Color::hex(0)));
        let mut editor = Editor::new(document);
        editor.view = editor.view.zoom_at(Point::ZERO, zoom);
        editor
    }

    #[test]
    fn scrolling_under_a_still_pointer_keeps_the_grabbed_point() {
        let mut editor = one_layer(1.);
        let at = Point::new(50., 50.);
        editor.pointer_down(at, NONE);
        for dy in [-40., -20., 15.] {
            editor.view = editor.view.pan_by((0., dy).into());
            editor.pointer_move(at, NONE);
            assert_eq!(editor.view.to_screen(bounds(&editor)[0].center()), at);
        }
        editor.view = editor.view.zoom_at(at, 2.);
        editor.pointer_move(at, NONE);
        editor.pointer_up();
        assert_eq!(editor.view.to_screen(bounds(&editor)[0].center()), at);
        editor.run(Command::Undo);
        assert_eq!(bounds(&editor)[0].center(), at);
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

    #[test]
    fn space_repositions_drawn_shape_and_suppresses_reparenting() {
        let mut editor = empty();
        editor.tool = Tool::Rectangle;
        editor.pointer_down((10.0, 10.0).into(), NONE);
        editor.pointer_move((50.0, 40.0).into(), NONE);
        let space = Modifiers {
            space: true,
            ..NONE
        };
        editor.pointer_move((70.0, 60.0).into(), space);
        editor.pointer_up();
        assert_eq!(bounds(&editor), [Rect::new(30.0, 30.0, 70.0, 60.0)]);

        // Moving with Space over a frame suppresses reparenting.
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let frame = document
            .add_node(Node::frame(
                page,
                "Target",
                Rect::new(200.0, 0.0, 400.0, 200.0),
            ))
            .unwrap();
        let rect = document
            .add_node(Node::rectangle(
                page,
                "Box",
                Rect::new(0.0, 0.0, 40.0, 40.0),
                Color::hex(0),
            ))
            .unwrap();
        let mut editor = Editor::new(document);
        editor.pointer_down((20.0, 20.0).into(), NONE);
        editor.pointer_move((250.0, 100.0).into(), space);
        assert!(editor.drop_target().is_none());
        editor.pointer_up();
        assert_eq!(editor.document.node(rect).unwrap().parent, page);
        assert_ne!(
            editor.document.node(rect).unwrap().parent,
            Parent::Node(frame)
        );
    }

    #[test]
    fn cmd_resize_on_frame_ignores_child_constraints() {
        use draftnook_doc::Constraint;

        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let frame = document
            .add_node(Node::frame(
                page,
                "Frame",
                Rect::new(0.0, 0.0, 100.0, 100.0),
            ))
            .unwrap();
        let mut child = Node::rectangle(
            Parent::Node(frame),
            "PinnedRight",
            Rect::new(60.0, 10.0, 90.0, 40.0),
            Color::hex(0),
        );
        child.constraints = [Constraint::End, Constraint::Start];
        let child = document.add_node(child).unwrap();
        let mut editor = Editor::new(document);
        editor.select(frame);

        // Resize right edge by +50px while holding Cmd/Ctrl -> child stays at x=60 (not 110).
        let cmd = Modifiers { ctrl: true, ..NONE };
        drag(&mut editor, (100.0, 50.0), (150.0, 50.0), cmd);
        assert_eq!(editor.document.node(frame).unwrap().size.width, 150.0);
        assert_eq!(
            editor.document.node(child).unwrap().transform.position.x,
            60.0
        );
    }
}
