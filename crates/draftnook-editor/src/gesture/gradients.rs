//! Moving a gradient and its stops on the canvas.

use draftnook_doc::kurbo::{Affine, Line, ParamCurve, ParamCurveNearest, Point, Vec2};
use draftnook_doc::{Color, Gradient, GradientKind, GradientStop, Node, NodeId, Op, Paint, Prop};

use super::{Action, Gesture, HANDLE_REACH};
use crate::{Editor, Tool};

/// The stops lie beside the line, so that they do not cover its ends. In pixels.
const STOP_DISTANCE: f64 = 16.0;
/// Around the center of an angular gradient, 1 is the distance of the end.
const RING: f64 = 0.7;

/// A stop of a gradient of the selected layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopPlace {
    pub is_stroke: bool,
    /// The place of the gradient in the list of fills or strokes.
    pub index: usize,
    pub stop: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Part {
    Start,
    End,
    /// How wide the gradient is across its line.
    Width,
    Stop(usize),
    /// A stop that does not exist yet.
    New {
        offset: f64,
    },
}

/// What the canvas shows of the chosen gradient. All points are on the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct GradientHandles {
    pub line: Line,
    pub width: Option<Point>,
    pub stops: Vec<(Point, Color)>,
    pub selected: usize,
}

impl StopPlace {
    fn gradient(self, node: &Node) -> Option<&Gradient> {
        let fill = match self.is_stroke {
            true => &node.strokes.get(self.index)?.fill,
            false => node.fills.get(self.index)?,
        };
        match &fill.paint {
            Paint::Gradient(gradient) => Some(gradient),
            _ => None,
        }
    }

    fn with_gradient(self, node: &Node, gradient: Gradient) -> Option<Prop> {
        let paint = Paint::Gradient(gradient);
        if self.is_stroke {
            let mut strokes = node.strokes.clone();
            strokes.get_mut(self.index)?.fill.paint = paint;
            Some(Prop::Strokes(strokes))
        } else {
            let mut fills = node.fills.clone();
            fills.get_mut(self.index)?.paint = paint;
            Some(Prop::Fills(fills))
        }
    }
}

impl Editor {
    /// The stop that was chosen last, if its layer is still selected and has it.
    pub fn stop_place(&self) -> Option<StopPlace> {
        let (id, place) = self.stop_place?;
        let count = place.gradient(self.shown().node(id)?)?.stops.len();
        (self.selection == [id] && place.stop < count).then_some(place)
    }

    /// Shows the gradient on the canvas until another layer is selected, or until Esc.
    pub fn choose_stop(&mut self, place: StopPlace) {
        if let [id] = self.selection[..] {
            self.stop_place = Some((id, place));
        }
    }

    /// Returns whether there was one. Then Delete has nothing else to do. The last two
    /// stops stay, because one color alone is no gradient.
    pub(crate) fn delete_stop(&mut self) -> bool {
        let Some((place, id, mut gradient)) = self.chosen() else {
            return false;
        };
        if gradient.stops.len() > 2 {
            gradient.stops.remove(place.stop);
            self.set_gradient(place, id, gradient);
            let stop = place.stop.saturating_sub(1);
            self.choose_stop(StopPlace { stop, ..place });
        }
        true
    }

    fn set_gradient(&mut self, place: StopPlace, id: NodeId, gradient: Gradient) {
        let node = self.document.node(id);
        let prop = node.and_then(|node| place.with_gradient(node, gradient));
        self.commit(
            prop.map(|prop| Op::Set { node: id, prop })
                .into_iter()
                .collect(),
        );
    }

    fn chosen(&self) -> Option<(StopPlace, NodeId, Gradient)> {
        let place = self.stop_place()?;
        let id = *self.selection.first()?;
        let gradient = place.gradient(self.document.node(id)?)?;
        Some((place, id, gradient.clone()))
    }

    pub fn gradient_handles(&self) -> Option<GradientHandles> {
        let place = self.stop_place()?;
        let item = self.scene().item(*self.selection.first()?)?;
        if self.tool != Tool::Move || self.is_typing() || item.locked {
            return None;
        }
        let gradient = place.gradient(self.shown().node(item.node)?)?;
        let to_page = item.transform * gradient.to_layer(item.size);
        let screen = |x: f64, y: f64| self.view.to_screen(to_page * Point::new(x, y));
        let line = Line::new(screen(0.0, 0.0), screen(1.0, 0.0));
        let along = line.p1 - line.p0;
        let side = along.turn_90() / along.hypot().max(1e-9) * STOP_DISTANCE;
        let stop = |stop: &GradientStop| {
            let point = if gradient.kind == GradientKind::Angular {
                let angle = stop.offset * std::f64::consts::TAU;
                screen(RING * angle.cos(), RING * angle.sin())
            } else {
                line.eval(stop.offset) + side
            };
            (point, stop.color)
        };
        Some(GradientHandles {
            line,
            width: (gradient.kind != GradientKind::Linear).then(|| screen(0.0, 1.0)),
            stops: gradient.stops.iter().map(stop).collect(),
            selected: place.stop,
        })
    }

    pub(super) fn press_gradient(&mut self, screen: Point) -> Option<Action> {
        let handles = self.gradient_handles()?;
        let place = self.stop_place()?;
        let is_near = |point: Point| point.distance(screen) <= HANDLE_REACH;
        let near = |(point, _): &(Point, Color)| point.distance(screen) <= 1.5 * HANDLE_REACH;
        let part = if let Some(stop) = handles.stops.iter().rposition(near) {
            self.choose_stop(StopPlace { stop, ..place });
            Part::Stop(stop)
        } else if is_near(handles.line.p1) {
            Part::End
        } else if is_near(handles.line.p0) {
            Part::Start
        } else if handles.width.is_some_and(is_near) {
            Part::Width
        } else {
            let nearest = handles.line.nearest(screen, 0.1);
            let is_angular = self.chosen()?.2.kind == GradientKind::Angular;
            if is_angular || nearest.distance_sq > HANDLE_REACH * HANDLE_REACH {
                return None;
            }
            Part::New { offset: nearest.t }
        };
        Some(Action::Gradient(part))
    }

    /// Also returns the index of the moved stop, which changes when it passes others.
    pub(super) fn drag_gradient(&self, gesture: &Gesture, part: Part) -> Option<(Op, usize)> {
        let (place, id, mut gradient) = self.chosen_before()?;
        let item = gesture.before.item(id)?;
        let to_layer = |screen| item.transform.inverse() * self.view.to_page(screen);
        let mut stop = place.stop;
        let set_offset = |gradient: &mut Gradient, index| {
            let point = gradient.to_layer(item.size).inverse() * to_layer(gesture.now);
            let offset = match gradient.kind {
                GradientKind::Angular => {
                    point.y.atan2(point.x).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU
                }
                _ => point.x.clamp(0.0, 1.0),
            };
            // Not finite if the gradient has no length.
            if offset.is_finite() {
                gradient.move_stop(index, offset)
            } else {
                index
            }
        };
        match part {
            Part::Stop(index) => stop = set_offset(&mut gradient, index),
            Part::New { offset } => {
                let color = gradient.color_at(offset);
                let index = gradient.stops.partition_point(|stop| stop.offset <= offset);
                gradient.stops.insert(index, GradientStop { offset, color });
                stop = index;
                if gesture.moved {
                    stop = set_offset(&mut gradient, index);
                }
            }
            Part::Start | Part::End | Part::Width => {
                let distance = to_layer(gesture.now) - to_layer(gesture.start);
                let old = gradient.to_layer(item.size);
                let new = moved(old, part, distance, gradient.kind)?;
                gradient.transform = Gradient::from_layer(new, item.size);
            }
        }
        let prop = place.with_gradient(self.document.node(id)?, gradient)?;
        Some((Op::Set { node: id, prop }, stop))
    }

    /// The gradient without the changes of the current drag. The index of the stop is
    /// from before, too.
    fn chosen_before(&self) -> Option<(StopPlace, NodeId, Gradient)> {
        let (id, place) = self.stop_place?;
        let gradient = place.gradient(self.document.node(id)?)?;
        Some((place, id, gradient.clone()))
    }
}

/// The columns of the matrix are the line of the gradient, its width and its start. The
/// width always stays at a right angle to the line. `None` if nothing would be left.
fn moved(old: Affine, part: Part, distance: Vec2, kind: GradientKind) -> Option<Affine> {
    let [a, b, c, d, x, y] = old.as_coeffs();
    let (mut line, mut width, mut start) = (Vec2::new(a, b), Vec2::new(c, d), Vec2::new(x, y));
    let is_linear = kind == GradientKind::Linear;
    match part {
        Part::Start if is_linear => {
            start += distance;
            line -= distance;
        }
        Part::Start => start += distance,
        Part::End => line += distance,
        Part::Width => {
            let direction = width / width.hypot();
            width = direction * (width + distance).dot(direction).max(0.0);
        }
        Part::Stop(_) | Part::New { .. } => {}
    }
    if part != Part::Width {
        let side = line.turn_90() / line.hypot();
        width = side
            * if is_linear {
                line.hypot()
            } else {
                width.hypot()
            };
    }
    let new = Affine::new([line.x, line.y, width.x, width.y, start.x, start.y]);
    (new.is_finite() && new.determinant().abs() > 1e-6).then_some(new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers, View};
    use draftnook_doc::kurbo::{Rect, Size};
    use draftnook_doc::{Document, Parent};

    /// A turned layer with a gradient from its left to its right edge.
    fn editor(kind: GradientKind) -> Editor {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(100.0, 100.0, 300.0, 200.0);
        let mut node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
        let stop = |offset, color| GradientStop {
            offset,
            color: Color::hex(color),
        };
        node.fills[0].paint = Paint::Gradient(Gradient {
            kind,
            stops: vec![stop(0.0, 0xFF0000), stop(1.0, 0x0000FF)],
            transform: Affine::IDENTITY,
        });
        node.transform.rotation = 90.0;
        let id = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        editor.set_canvas_size(Size::new(600.0, 400.0));
        editor.view = View::default();
        editor.selection = vec![id];
        editor.choose_stop(StopPlace {
            is_stroke: false,
            index: 0,
            stop: 0,
        });
        editor
    }

    fn drag(editor: &mut Editor, start: Point, end: Point) {
        editor.pointer_down(start, Modifiers::NONE);
        editor.pointer_move(end, Modifiers::NONE);
        editor.pointer_up();
    }

    fn near(actual: Point, expected: (f64, f64)) {
        assert!(actual.distance(expected.into()) < 1e-6, "{actual:?}");
    }

    #[test]
    fn the_ends_follow_the_pointer_on_a_turned_layer() {
        let mut editor = editor(GradientKind::Linear);
        let line = editor.gradient_handles().unwrap().line;
        near(line.p0, (250.0, 50.0));
        near(line.p1, (250.0, 250.0));
        drag(&mut editor, line.p1, (200.0, 150.0).into());
        let line = editor.gradient_handles().unwrap().line;
        near(line.p0, (250.0, 50.0));
        near(line.p1, (200.0, 150.0));
        editor.run(Command::Undo);
        near(editor.gradient_handles().unwrap().line.p1, (250.0, 250.0));
    }

    #[test]
    fn a_click_on_the_line_adds_a_stop_and_delete_removes_it() {
        let mut editor = editor(GradientKind::Linear);
        let middle = Point::new(250.0, 150.0);
        drag(&mut editor, middle, middle);
        let handles = editor.gradient_handles().unwrap();
        assert_eq!((handles.stops.len(), handles.selected), (3, 1));
        assert!((handles.stops[1].1.red - 0.5).abs() < 1e-6);

        // Past the last one, and still chosen.
        let start = handles.stops[1].0;
        drag(&mut editor, start, start + Vec2::new(0.0, 200.0));
        let handles = editor.gradient_handles().unwrap();
        assert_eq!(handles.selected, 1);
        near(handles.stops[1].0, (234.0, 250.0));

        editor.run(Command::Delete);
        assert_eq!(editor.gradient_handles().unwrap().stops.len(), 2);
        editor.cancel();
        assert!(editor.gradient_handles().is_none());
        assert_eq!(editor.selection.len(), 1);
        editor.run(Command::Delete);
        assert!(editor.selection.is_empty());
    }

    #[test]
    fn a_radial_gradient_moves_and_has_a_width() {
        let mut editor = editor(GradientKind::Radial);
        let handles = editor.gradient_handles().unwrap();
        // The layer is half as high as wide.
        near(handles.width.unwrap(), (150.0, 50.0));
        drag(&mut editor, handles.width.unwrap(), (200.0, 70.0).into());
        near(
            editor.gradient_handles().unwrap().width.unwrap(),
            (200.0, 50.0),
        );
        drag(&mut editor, handles.line.p0, (260.0, 60.0).into());
        let handles = editor.gradient_handles().unwrap();
        near(handles.line.p1, (260.0, 260.0));
        near(handles.width.unwrap(), (210.0, 60.0));
    }
}
