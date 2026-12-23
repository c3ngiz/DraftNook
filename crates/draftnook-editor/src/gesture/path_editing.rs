//! Changing the points of a path directly on the canvas.

use std::collections::BTreeSet;

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Vec2};
use draftnook_doc::{Document, Node, NodeId, NodeKind, Op, Prop};
use draftnook_vector::{AnchorKind, Contour, Side, contours, join, path};

use super::pen::{Continued, fitted, in_steps, on_other};
use super::{Action, Gesture, HANDLE_REACH};
use crate::snap::Snap;
use crate::{Editor, Modifiers};

/// Which contour, and which of its anchors.
pub type PointIndex = (usize, usize);

/// The path that is being edited. Its points are read from the document each time, so
/// undo needs no code here.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PathEdit {
    pub node: NodeId,
    pub selected: BTreeSet<PointIndex>,
    /// A point that the last click has added.
    pub added: Option<PointIndex>,
    /// Whether the last click was on a point that the one before has added.
    pub is_second_click: bool,
}

/// The selected points as the inspector shows them. `None` where they differ.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectedPoints {
    /// X and Y, as the position of the layer itself.
    pub place: [Option<f64>; 2],
    pub is_smooth: Option<bool>,
    /// The end of a path cannot be smooth.
    pub can_be_smooth: bool,
}

/// What the canvas shows of an edited path.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownPath {
    /// Leads from the points to the page.
    pub transform: Affine,
    pub contours: Vec<Contour>,
    pub selected: BTreeSet<PointIndex>,
}

impl ShownPath {
    /// The path on the page.
    pub fn line(&self) -> BezPath {
        self.transform * path(&self.contours)
    }

    /// Every anchor with its place on the page.
    pub fn points(&self) -> impl Iterator<Item = (PointIndex, Point)> {
        let contours = self.contours.iter().enumerate();
        contours.flat_map(move |(contour, all)| {
            let anchors = all.anchors.iter().enumerate();
            anchors.map(move |(index, anchor)| ((contour, index), self.transform * anchor.point))
        })
    }
}

impl ShownPath {
    /// The handles of the selected points: which one it is, and the places on the page of
    /// the point and of the handle.
    pub fn handles(&self) -> impl Iterator<Item = (PointIndex, Side, Point, Point)> {
        self.selected.iter().flat_map(move |(contour, index)| {
            let anchor = self.contours.get(*contour);
            let anchor = anchor.and_then(|contour| contour.anchors.get(*index));
            Side::BOTH.into_iter().filter_map(move |side| {
                let anchor = anchor?;
                let handle = anchor.handle(side);
                let ends = [anchor.point, anchor.point + handle];
                let [from, to] = ends.map(|end| self.transform * end);
                (handle != Vec2::ZERO).then_some(((*contour, *index), side, from, to))
            })
        })
    }
}

impl Editor {
    pub(crate) fn can_edit_path(&self, id: NodeId) -> bool {
        // The content of an instance comes from its component.
        let node = self.document.node(id);
        node.is_some_and(|node| matches!(node.kind, NodeKind::Path(_)) && !node.locked)
            && self.document.origin(id).is_none()
    }

    pub(crate) fn edit_path(&mut self, id: NodeId) {
        self.selection = vec![id];
        self.path_edit = Some(PathEdit {
            node: id,
            selected: BTreeSet::new(),
            added: None,
            is_second_click: false,
        });
    }

    /// Ends when anything else is selected, no matter how.
    pub(crate) fn check_path_edit(&mut self) {
        if let Some(edit) = &self.path_edit
            && (self.selection != [edit.node] || !self.can_edit_path(edit.node))
        {
            self.path_edit = None;
        }
        let Some(shown) = self.edited_path() else {
            return;
        };
        // Undo can remove points.
        if let Some(edit) = &mut self.path_edit {
            let all: BTreeSet<_> = shown.points().map(|(index, _)| index).collect();
            edit.selected.retain(|index| all.contains(index));
        }
    }

    /// The points of the edited path, also during a gesture.
    pub fn edited_path(&self) -> Option<ShownPath> {
        self.path_in(self.shown())
    }

    fn path_in(&self, document: &Document) -> Option<ShownPath> {
        let edit = self.path_edit.as_ref()?;
        Some(ShownPath {
            selected: edit.selected.clone(),
            ..shown_path(document, edit.node)?
        })
    }

    /// An open end of the edited path, or of the only selected layer.
    pub(super) fn open_end_at(&self, screen: Point) -> Option<(NodeId, PointIndex)> {
        let [id] = self.selection[..] else {
            return None;
        };
        if !self.can_edit_path(id) {
            return None;
        }
        let shown = shown_path(&self.document, id)?;
        let page = self.view.to_page(screen);
        let reach = HANDLE_REACH / self.view.zoom();
        let near = shown.points().find(|((contour, index), at)| {
            shown.contours[*contour].is_end(*index) && at.distance(page) <= reach
        });
        near.map(|(index, _)| (id, index))
    }

    /// Adds a line on the page to the edited path, or puts it in the place of the one that
    /// it goes on with.
    pub(super) fn add_line(&mut self, line: Contour, continued: Option<Continued>) {
        let Some(mut shown) = self.path_in(&self.document) else {
            return;
        };
        let mut line = on_other(line, shown.transform.inverse());
        match continued {
            Some(old) => {
                if old.is_reversed {
                    line.reverse();
                }
                shown.contours[old.contour] = line;
            }
            None => shown.contours.push(line),
        }
        let ops = self.set_contours(&shown.contours);
        self.commit(ops.unwrap_or_default());
    }

    /// The path after connecting the two selected ends, if that is what is selected.
    fn joined(&self) -> Option<Vec<Contour>> {
        let mut shown = self.path_in(&self.document)?;
        let selected: Vec<_> = shown.selected.iter().copied().collect();
        let [first, second] = selected[..] else {
            return None;
        };
        join(&mut shown.contours, first, second).then_some(shown.contours)
    }

    pub(crate) fn can_join_points(&self) -> bool {
        self.joined().is_some()
    }

    pub(crate) fn join_points(&mut self) {
        let ops = self.joined().and_then(|joined| self.set_contours(&joined));
        self.commit(ops.unwrap_or_default());
        if let Some(edit) = &mut self.path_edit {
            edit.selected.clear();
        }
    }

    /// The handle of a selected point here, unless the point itself is closer.
    fn curve_handle_at(&self, screen: Point) -> Option<(PointIndex, Side)> {
        let page = self.view.to_page(screen);
        let shown = self.edited_path()?;
        let near = shown.handles().filter_map(|(index, side, from, to)| {
            let distance = to.distance(page);
            let is_near = distance <= HANDLE_REACH / self.view.zoom();
            (is_near && distance < from.distance(page)).then_some((index, side, distance))
        });
        near.min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(index, side, _)| (index, side))
    }

    /// Which contour is here, the anchor before this place, and how far it is on the way
    /// to the next one.
    fn curve_at(&self, screen: Point) -> Option<(usize, usize, f64)> {
        let page = self.view.to_page(screen);
        let shown = self.edited_path()?;
        let point = shown.transform.inverse() * page;
        let contours = shown.contours.iter().enumerate();
        let near = contours.filter_map(|(contour, all)| {
            let (index, t, distance) = all.nearest(point)?;
            let is_near = distance <= HANDLE_REACH / self.view.zoom();
            is_near.then_some(((contour, index, t), distance))
        });
        near.min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(place, _)| place)
    }

    fn point_at(&self, screen: Point) -> Option<PointIndex> {
        let page = self.view.to_page(screen);
        let reach = HANDLE_REACH / self.view.zoom();
        let shown = self.edited_path()?;
        let near = shown.points().map(|(index, at)| (index, at.distance(page)));
        let near = near.filter(|(_, distance)| *distance <= reach);
        near.min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    pub(super) fn press_path(&mut self, now: Point, modifiers: Modifiers) -> Option<Action> {
        if let Some((point, side)) = self.curve_handle_at(now) {
            return Some(Action::CurveHandle { point, side });
        }
        let point = self.point_at(now);
        if point.is_none()
            && let Some((contour, index, t)) = self.curve_at(now)
        {
            return Some(Action::Bend { contour, index, t });
        }
        let edit = self.path_edit.as_mut()?;
        edit.is_second_click = point.is_some() && edit.added.take() == point;
        let Some(point) = point else {
            let before = edit.selected.clone();
            if !modifiers.shift {
                edit.selected.clear();
            }
            return Some(Action::PointMarquee { before });
        };
        let is_selected = edit.selected.contains(&point);
        if modifiers.shift && is_selected {
            edit.selected.remove(&point);
        } else if !is_selected {
            if !modifiers.shift {
                edit.selected.clear();
            }
            edit.selected.insert(point);
        }
        Some(Action::Points { pressed: point })
    }

    /// A click on one of several selected points means only this one.
    pub(super) fn click_point(&mut self, pressed: PointIndex, modifiers: Modifiers) {
        if let Some(edit) = self.path_edit.as_mut().filter(|_| !modifiers.shift) {
            edit.selected = BTreeSet::from([pressed]);
        }
    }

    pub(super) fn select_points(&mut self, area: Rect, mut kept: BTreeSet<PointIndex>) {
        let Some(shown) = self.edited_path() else {
            return;
        };
        let inside = shown.points().filter(|(_, point)| area.contains(*point));
        kept.extend(inside.map(|(index, _)| index));
        if let Some(edit) = &mut self.path_edit {
            edit.selected = kept;
        }
    }

    pub(super) fn drag_points(&self, gesture: &Gesture, pressed: PointIndex) -> Option<Vec<Op>> {
        self.move_points(self.points_snap(gesture, pressed)?.0)
    }

    /// How far the points move on the page. The pressed one snaps to those that stay.
    pub(super) fn points_snap(
        &self,
        gesture: &Gesture,
        pressed: PointIndex,
    ) -> Option<(Vec2, Snap)> {
        let shown = self.path_in(&self.document)?;
        let start = shown.points().find(|(index, _)| *index == pressed)?.1;
        let mut distance = self.view.to_page(gesture.now) - self.view.to_page(gesture.start);
        if gesture.modifiers.shift {
            match distance.x.abs() >= distance.y.abs() {
                true => distance.y = 0.0,
                false => distance.x = 0.0,
            }
            return Some((self.whole(start, distance), Snap::default()));
        }
        let distance = self.whole(start, distance);
        let others = shown.points();
        let others = others.filter(|(index, _)| !shown.selected.contains(index));
        let others: Vec<_> = others.map(|(_, point)| point).collect();
        let snap = self.snap_to_points(start + distance, &others, gesture.modifiers);
        Some((distance + snap.offset, snap))
    }

    /// Alt moves the handle without the other one, and Shift only in steps of 45 degrees.
    pub(super) fn drag_handle(
        &self,
        gesture: &Gesture,
        (contour, index): PointIndex,
        side: Side,
    ) -> Option<Vec<Op>> {
        let mut shown = self.path_in(&self.document).filter(|_| gesture.moved)?;
        let to_layer = shown.transform.inverse();
        let anchor = shown.contours.get_mut(contour)?.anchors.get_mut(index)?;
        let mut handle = to_layer * self.page_point(gesture.now) - anchor.point;
        if gesture.modifiers.shift {
            handle = in_steps(handle);
        }
        anchor.set_handle(side, handle, gesture.modifiers.alt);
        self.set_contours(&shown.contours)
    }

    pub(super) fn drag_curve(
        &self,
        gesture: &Gesture,
        contour: usize,
        index: usize,
        t: f64,
    ) -> Option<Vec<Op>> {
        let mut shown = self.path_in(&self.document).filter(|_| gesture.moved)?;
        let to_layer = shown.transform.inverse();
        let distance = self.distance(gesture);
        let distance = to_layer * distance.to_point() - to_layer * Point::ZERO;
        shown.contours.get_mut(contour)?.bend(index, t, distance);
        self.set_contours(&shown.contours)
    }

    /// Adds a point where the path was clicked.
    pub(super) fn add_point(&mut self, contour: usize, index: usize, t: f64) {
        let Some(mut shown) = self.path_in(&self.document) else {
            return;
        };
        let all = shown.contours.get_mut(contour);
        let Some(new) = all.and_then(|contour| contour.insert(index, t)) else {
            return;
        };
        let ops = self.set_contours(&shown.contours);
        self.commit(ops.unwrap_or_default());
        if let Some(edit) = &mut self.path_edit {
            edit.selected = BTreeSet::from([(contour, new)]);
            edit.added = Some((contour, new));
        }
    }

    /// Connects the neighbors of the selected points. A path without a line disappears.
    pub(crate) fn delete_points(&mut self) {
        let Some(mut shown) = self.path_in(&self.document) else {
            return;
        };
        // From the last one, because each one moves those behind it.
        for (contour, index) in shown.selected.iter().rev() {
            shown.contours[*contour].anchors.remove(*index);
        }
        shown.contours.retain(|contour| contour.anchors.len() > 1);
        let ops = match shown.contours[..] {
            [] => Some(vec![Op::Remove {
                node: self.selection[0],
            }]),
            _ if shown.selected.is_empty() => None,
            _ => self.set_contours(&shown.contours),
        };
        self.commit(ops.unwrap_or_default());
        if let Some(edit) = &mut self.path_edit {
            edit.selected.clear();
        }
    }

    pub fn selected_points(&self) -> Option<SelectedPoints> {
        let shown = self.edited_path()?;
        let node = self.shown().node(self.path_edit.as_ref()?.node)?;
        let place = node.transform.to_affine(node.size);
        let all = shown.selected.iter().filter_map(|(contour, index)| {
            let contour = shown.contours.get(*contour)?;
            let anchor = contour.anchors.get(*index)?;
            let at = place * anchor.point;
            // What looks the same should not be called mixed.
            let at = [at.x, at.y].map(|value| (value * 100.0).round() / 100.0);
            Some((
                at,
                anchor.kind() != AnchorKind::Corner,
                contour.is_between(*index),
            ))
        });
        let all: Vec<_> = all.collect();
        let first = all.first()?;
        let common = |axis: usize| all.iter().all(|other| other.0[axis] == first.0[axis]);
        let is_smooth = all.iter().all(|other| other.1 == first.1);
        Some(SelectedPoints {
            place: [0, 1].map(|axis| common(axis).then_some(first.0[axis])),
            is_smooth: is_smooth.then_some(first.1),
            can_be_smooth: all.iter().any(|other| other.2),
        })
    }

    /// Changes one coordinate of the selected points, 0 for X and 1 for Y.
    pub fn place_points(&self, axis: usize, change: impl Fn(f64) -> f64) -> Option<Vec<Op>> {
        let mut shown = self.path_in(&self.document)?;
        let node = self.document.node(self.path_edit.as_ref()?.node)?;
        let place = node.transform.to_affine(node.size);
        for (contour, index) in &shown.selected {
            let contour = shown.contours.get_mut(*contour)?;
            let anchor = contour.anchors.get_mut(*index)?;
            let mut at = place * anchor.point;
            let coordinate = if axis == 0 { &mut at.x } else { &mut at.y };
            *coordinate = change(*coordinate);
            anchor.point = place.inverse() * at;
        }
        self.set_contours(&shown.contours)
    }

    pub fn smooth_points(&self, is_smooth: bool) -> Option<Vec<Op>> {
        let mut shown = self.path_in(&self.document)?;
        for (contour, index) in &shown.selected {
            shown
                .contours
                .get_mut(*contour)?
                .set_smooth(*index, is_smooth);
        }
        self.set_contours(&shown.contours)
    }

    /// Switches the point here between a corner and a smooth one.
    pub(super) fn toggle_point(&mut self, screen: Point) {
        // A double-click on the path adds a point with its first click, and that is all.
        if self
            .path_edit
            .as_ref()
            .is_some_and(|edit| edit.is_second_click)
        {
            return;
        }
        let ops = self.point_at(screen).and_then(|(contour, index)| {
            let mut shown = self.path_in(&self.document)?;
            shown.contours.get_mut(contour)?.toggle_corner(index);
            self.set_contours(&shown.contours)
        });
        if let Some(ops) = ops {
            self.commit(ops);
        }
    }

    /// Moves the selected points by a distance on the page.
    pub(super) fn move_points(&self, distance: Vec2) -> Option<Vec<Op>> {
        let mut shown = self.path_in(&self.document)?;
        if distance == Vec2::ZERO || shown.selected.is_empty() {
            return None;
        }
        let to_layer = shown.transform.inverse();
        let distance = to_layer * distance.to_point() - to_layer * Point::ZERO;
        for (contour, index) in &shown.selected {
            let contour = shown.contours.get_mut(*contour)?;
            contour.anchors.get_mut(*index)?.point += distance;
        }
        self.set_contours(&shown.contours)
    }

    /// Gives the edited layer a new path. Its box always fits exactly around it.
    fn set_contours(&self, contours: &[Contour]) -> Option<Vec<Op>> {
        let id = self.path_edit.as_ref()?.node;
        let node = self.document.node(id)?;
        with_contours(node, contours)
            .map(|props| props.map(|prop| Op::Set { node: id, prop }).to_vec())
    }
}

/// The properties that give a path new points.
pub(crate) fn with_contours(node: &Node, contours: &[Contour]) -> Option<[Prop; 3]> {
    let NodeKind::Path(old) = &node.kind else {
        return None;
    };
    let (outline, area) = fitted(path(contours), old.fill_rule);
    let size = area.size();
    let place = node.transform.to_affine(node.size);
    let place = place * Affine::translate(area.origin().to_vec2());
    Some([
        Prop::Kind(NodeKind::Path(outline)),
        Prop::Transform(node.transform.with_affine(place, size)),
        Prop::Size(size),
    ])
}

/// The path of a layer, with nothing selected.
fn shown_path(document: &Document, id: NodeId) -> Option<ShownPath> {
    let node = document.node(id)?;
    let NodeKind::Path(outline) = &node.kind else {
        return None;
    };
    Some(ShownPath {
        transform: document.to_page(node.parent) * node.transform.to_affine(node.size),
        contours: contours(&outline.stretched(node.size)),
        selected: BTreeSet::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use crate::gesture::tests::drag;
    use draftnook_doc::kurbo::{ParamCurve, PathSeg, Size};
    use draftnook_doc::{Color, FillRule, Outline, Parent};

    /// An editor with this path at (0, 0), 100 x 100 in size, which is being edited.
    pub(super) fn example(path: &str, rotation: f64) -> Editor {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let size = Size::new(100.0, 100.0);
        let kind = NodeKind::Path(Outline {
            path: BezPath::from_svg(path).unwrap(),
            size,
            fill_rule: FillRule::NonZero,
        });
        let mut node = Node::shape(page, "Path", size.to_rect(), Color::hex(0), kind);
        node.transform.rotation = rotation;
        let id = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        editor.select(id);
        editor.run(Command::SelectChildren);
        assert!(editor.path_edit.is_some());
        editor
    }

    /// All points on the page, rounded.
    pub(super) fn points(editor: &Editor) -> Vec<(f64, f64)> {
        let shown = editor.edited_path().unwrap();
        let round = |value: f64| (value * 1000.0).round() / 1000.0 + 0.0;
        let points = shown.points().map(|(_, at)| (round(at.x), round(at.y)));
        points.collect()
    }

    const TRIANGLE: &str = "M0 0L100 0L100 100Z";

    #[test]
    fn only_the_dragged_point_moves() {
        for (rotation, corners) in [
            (0.0, [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)]),
            (90.0, [(100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]),
        ] {
            let mut editor = example(TRIANGLE, rotation);
            assert_eq!(points(&editor), corners);
            let before = editor.document.clone();
            let end = (corners[0].0 - 30.0, corners[0].1 - 20.0);
            drag(&mut editor, corners[0], end, Modifiers::NONE);
            assert_eq!(points(&editor), [end, corners[1], corners[2]]);
            // The box fits again.
            let node = editor.document.node(editor.selection[0]).unwrap();
            let width = if rotation == 0.0 { 130.0 } else { 120.0 };
            assert!((node.size.width - width).abs() < 1e-6, "{}", node.size);
            editor.run(Command::Undo);
            assert_eq!(editor.document, before);
            assert!(editor.path_edit.is_some());
        }
    }

    #[test]
    fn handles_and_curves_can_be_dragged() {
        // The middle point has two equal handles.
        let mut editor = example("M0 100C0 50 0 0 50 0C100 0 100 50 100 100", 0.0);
        drag(&mut editor, (50.0, 0.0), (50.0, 0.0), Modifiers::NONE);
        drag(&mut editor, (100.0, 0.0), (90.0, 10.0), Modifiers::NONE);
        let handles = |editor: &Editor| {
            let shown = editor.edited_path().unwrap();
            let ends: Vec<_> = shown.handles().map(|(.., to)| to.round()).collect();
            ends
        };
        assert_eq!(
            handles(&editor),
            [(10.0, -10.0), (90.0, 10.0)].map(Point::from)
        );

        // The end stays where it is when the curve is dragged.
        let before = editor.document.clone();
        let line = editor.edited_path().unwrap();
        let PathSeg::Cubic(curve) = line.contours[0].segment(0).unwrap() else {
            panic!("not a curve");
        };
        let start = line.transform * curve.eval(0.5);
        let end = start + Vec2::new(-20.0, 0.0);
        drag(&mut editor, start.into(), end.into(), Modifiers::NONE);
        assert_eq!(points(&editor)[0], (0.0, 100.0));
        let line = editor.edited_path().unwrap();
        let (_, _, distance) = line.contours[0]
            .nearest(line.transform.inverse() * end)
            .unwrap();
        assert!(distance < 1.0, "{distance}");
        editor.run(Command::Undo);
        assert_eq!(editor.document, before);

        editor.double_click((50.0, 0.0).into());
        assert!(handles(&editor).is_empty());
    }

    #[test]
    fn points_are_added_and_deleted() {
        let mut editor = example(TRIANGLE, 0.0);
        let before = editor.document.clone();
        // A double-click only adds a point.
        for _ in 0..2 {
            drag(&mut editor, (50.0, 0.0), (50.0, 0.0), Modifiers::NONE);
        }
        editor.double_click((50.0, 0.0).into());
        let corners = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)];
        assert_eq!(
            points(&editor),
            [corners[0], (50.0, 0.0), corners[1], corners[2]]
        );
        let selected = editor.selected_points().unwrap();
        assert_eq!(selected.place, [Some(50.0), Some(0.0)]);
        assert_eq!(selected.is_smooth, Some(false));

        editor.commit(editor.place_points(1, |y| y - 20.0).unwrap());
        assert_eq!(points(&editor)[1], (50.0, -20.0));
        editor.commit(editor.smooth_points(true).unwrap());
        assert_eq!(editor.selected_points().unwrap().is_smooth, Some(true));
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        editor.run(Command::Delete);
        assert_eq!(points(&editor), corners);

        // Without a line, nothing is left.
        drag(&mut editor, (50.0, -20.0), (120.0, 120.0), Modifiers::NONE);
        editor.run(Command::Delete);
        assert!(editor.scene().items.is_empty());
        for _ in 0..3 {
            editor.run(Command::Undo);
        }
        assert_eq!(editor.document, before);
    }

    #[test]
    fn several_points_move_together() {
        let mut editor = example(TRIANGLE, 0.0);
        drag(&mut editor, (80.0, -20.0), (120.0, 120.0), Modifiers::NONE);
        assert_eq!(editor.edited_path().unwrap().selected.len(), 2);
        editor.nudge(Vec2::new(0.0, 5.0));
        assert_eq!(points(&editor), [(0.0, 0.0), (100.0, 5.0), (100.0, 105.0)]);
        // A click selects only one of them again.
        drag(&mut editor, (100.0, 5.0), (100.0, 5.0), Modifiers::NONE);
        assert_eq!(editor.edited_path().unwrap().selected.len(), 1);
        editor.cancel();
        assert!(editor.path_edit.is_none());
        assert_eq!(editor.selection.len(), 1);
    }
}
