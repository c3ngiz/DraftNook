//! Changes of a path that keep it smooth where it was smooth.

use draftnook_doc::kurbo::{CubicBez, Line, ParamCurveNearest, PathSeg, Point, Vec2};

use crate::contour::NEAR;
use crate::{Anchor, AnchorKind, Contour};

/// How exact the nearest point on a curve is found.
const ACCURACY: f64 = 1e-6;

/// One of the two handles of an anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

impl Side {
    pub const BOTH: [Self; 2] = [Self::Before, Self::After];
}

impl Anchor {
    pub fn handle(&self, side: Side) -> Vec2 {
        match side {
            Side::Before => self.before,
            Side::After => self.after,
        }
    }

    /// The other handle follows, so that the kind of the anchor stays. If `alone`, it does
    /// not.
    pub fn set_handle(&mut self, side: Side, new: Vec2, alone: bool) {
        let kind = self.kind();
        let (this, other) = match side {
            Side::Before => (&mut self.before, &mut self.after),
            Side::After => (&mut self.after, &mut self.before),
        };
        *this = new;
        if alone || new == Vec2::ZERO {
            return;
        }
        match kind {
            AnchorKind::Corner => {}
            AnchorKind::Smooth => *other = new.normalize() * -other.hypot(),
            AnchorKind::Symmetric => *other = -new,
        }
    }
}

impl Contour {
    /// The index of the next anchor, if there is one.
    fn next(&self, index: usize) -> Option<usize> {
        match index + 1 < self.anchors.len() {
            true => Some(index + 1),
            false => self.is_closed.then_some(0),
        }
    }

    fn previous(&self, index: usize) -> Option<usize> {
        match index {
            0 => self.anchors.len().checked_sub(1).filter(|_| self.is_closed),
            _ => Some(index - 1),
        }
    }

    /// The line or curve from this anchor to the next one.
    pub fn segment(&self, index: usize) -> Option<PathSeg> {
        let from = self.anchors.get(index)?;
        let to = self.anchors.get(self.next(index)?)?;
        if from.after == Vec2::ZERO && to.before == Vec2::ZERO {
            return Some(PathSeg::Line(Line::new(from.point, to.point)));
        }
        Some(PathSeg::Cubic(CubicBez::new(
            from.point,
            from.point + from.after,
            to.point + to.before,
            to.point,
        )))
    }

    /// The anchor before the closest place on the path, how far that is on the way to the
    /// next anchor, from 0 to 1, and its distance.
    pub fn nearest(&self, point: Point) -> Option<(usize, f64, f64)> {
        let segments = (0..self.anchors.len()).filter_map(|index| {
            let nearest = self.segment(index)?.nearest(point, ACCURACY);
            Some((index, nearest.t, nearest.distance_sq.sqrt()))
        });
        segments.min_by(|a, b| a.2.total_cmp(&b.2))
    }

    /// Moves the place `t` of a curve, whose ends stay. A straight line stays straight and
    /// moves with its ends.
    pub fn bend(&mut self, index: usize, t: f64, distance: Vec2) {
        let (Some(next), Some(segment)) = (self.next(index), self.segment(index)) else {
            return;
        };
        if matches!(segment, PathSeg::Line(_)) {
            self.anchors[index].point += distance;
            if next != index {
                self.anchors[next].point += distance;
            }
            return;
        }
        // How much a handle moves this place. Close to an end, the handles would have to
        // move very far.
        let t = t.clamp(0.1, 0.9);
        let first = 3.0 * (1.0 - t).powi(2) * t;
        let second = 3.0 * (1.0 - t) * t.powi(2);
        let sum = first.powi(2) + second.powi(2);
        let from = &mut self.anchors[index];
        from.set_handle(Side::After, from.after + distance * (first / sum), false);
        let to = &mut self.anchors[next];
        to.set_handle(Side::Before, to.before + distance * (second / sum), false);
    }

    /// The same line, drawn from the other side.
    pub fn reverse(&mut self) {
        self.anchors.reverse();
        for anchor in &mut self.anchors {
            std::mem::swap(&mut anchor.before, &mut anchor.after);
        }
    }

    /// Whether an open line starts or ends at this anchor.
    pub fn is_end(&self, index: usize) -> bool {
        !self.is_closed && (index == 0 || index + 1 == self.anchors.len())
    }

    /// Whether there is a line on both sides of this anchor.
    pub fn is_between(&self, index: usize) -> bool {
        self.previous(index).is_some() && self.next(index).is_some()
    }

    /// Makes a corner smooth, and everything else a corner.
    pub fn toggle_corner(&mut self, index: usize) {
        if let Some(anchor) = self.anchors.get(index) {
            let is_plain = anchor.before == Vec2::ZERO && anchor.after == Vec2::ZERO;
            self.set_smooth(index, is_plain);
        }
    }

    /// A corner has no handles. New handles of a smooth point run in the direction from the
    /// last to the next anchor. The end of a path cannot be smooth.
    pub fn set_smooth(&mut self, index: usize, is_smooth: bool) {
        let Some(anchor) = self.anchors.get(index).copied() else {
            return;
        };
        let mut new = Anchor::corner(anchor.point);
        if is_smooth {
            let place = |index: Option<usize>| Some(self.anchors.get(index?)?.point);
            let neighbors = (place(self.previous(index)), place(self.next(index)));
            let (Some(previous), Some(next)) = neighbors else {
                return;
            };
            if anchor.kind() != AnchorKind::Corner || previous.distance(next) <= ACCURACY {
                return;
            }
            let direction = (next - previous).normalize();
            new.before = direction * (-anchor.point.distance(previous) / 3.0);
            new.after = direction * (anchor.point.distance(next) / 3.0);
        }
        self.anchors[index] = new;
    }

    /// Adds an anchor at the place `t` after another one, without changing the shape.
    /// Returns its index.
    pub fn insert(&mut self, index: usize, t: f64) -> Option<usize> {
        let next = self.next(index)?;
        let new = match self.segment(index)? {
            PathSeg::Line(line) => Anchor::corner(line.p0.lerp(line.p1, t)),
            // De Casteljau: the handles of both halves come from dividing the lines between
            // the old points in the same ratio, three times.
            PathSeg::Cubic(CubicBez { p0, p1, p2, p3 }) => {
                let (a, b, c) = (p0.lerp(p1, t), p1.lerp(p2, t), p2.lerp(p3, t));
                let (before, after) = (a.lerp(b, t), b.lerp(c, t));
                let point = before.lerp(after, t);
                self.anchors[index].after = a - p0;
                self.anchors[next].before = c - p3;
                Anchor {
                    point,
                    before: before - point,
                    after: after - point,
                }
            }
            // `segment` never returns one of these.
            PathSeg::Quad(_) => return None,
        };
        self.anchors.insert(index + 1, new);
        Some(index + 1)
    }
}

/// Connects two open ends with a straight line, or makes them one anchor if they are in the
/// same place. An anchor is given by the index of its contour and its own. The first contour
/// keeps its direction, because the direction decides which areas are holes. Returns whether
/// this was possible.
pub fn join(contours: &mut Vec<Contour>, first: (usize, usize), second: (usize, usize)) -> bool {
    let is_end = |(contour, index): (usize, usize)| {
        let contour: Option<&Contour> = contours.get(contour);
        contour.is_some_and(|contour| contour.is_end(index))
    };
    if first == second || !is_end(first) || !is_end(second) {
        return false;
    }
    if first.0 == second.0 {
        contours[first.0].close();
        return true;
    }
    let mut end = contours[second.0].clone();
    let start = &mut contours[first.0];
    // The first one has to end where the second one starts.
    let is_reversed = first.1 == 0;
    if is_reversed {
        start.reverse();
    }
    if second.1 != 0 {
        end.reverse();
    }
    let mut others = end.anchors.into_iter().peekable();
    if let (Some(last), Some(next)) = (start.anchors.last_mut(), others.peek())
        && last.point.distance(next.point) <= NEAR
    {
        last.after = next.after;
        others.next();
    }
    start.anchors.extend(others);
    if is_reversed {
        start.reverse();
    }
    contours.remove(second.0);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contours;
    use draftnook_doc::kurbo::{BezPath, ParamCurve};

    fn place_on(contour: &Contour, index: usize, t: f64) -> Option<Point> {
        Some(contour.segment(index)?.eval(t))
    }

    fn contour(path: &str) -> Contour {
        contours(&BezPath::from_svg(path).unwrap()).remove(0)
    }

    #[test]
    fn the_other_handle_follows_by_kind() {
        for (before, alone, expected) in [
            // Symmetric, smooth, and a corner.
            ((-10.0, 0.0), false, (0.0, -20.0)),
            ((-5.0, 0.0), false, (0.0, -5.0)),
            ((0.0, 7.0), false, (0.0, 7.0)),
            ((-10.0, 0.0), true, (-10.0, 0.0)),
        ] {
            let mut anchor = Anchor {
                point: Point::new(50.0, 50.0),
                before: before.into(),
                after: Vec2::new(10.0, 0.0),
            };
            anchor.set_handle(Side::After, Vec2::new(0.0, 20.0), alone);
            assert_eq!(anchor.after, Vec2::new(0.0, 20.0));
            assert_eq!(anchor.before, expected.into(), "{before:?}");
        }
    }

    #[test]
    fn a_dragged_curve_follows_the_pointer() {
        let mut curve = contour("M0 0C0 50 100 50 100 0");
        for t in [0.2, 0.5, 0.8] {
            let before = place_on(&curve, 0, t).unwrap();
            curve.bend(0, t, Vec2::new(7.0, 20.0));
            let after = place_on(&curve, 0, t).unwrap();
            assert!((after - before - Vec2::new(7.0, 20.0)).hypot() < 1e-9);
        }
        assert_eq!(curve.anchors[1].point, Point::new(100.0, 0.0));

        let mut line = contour("M0 0L100 0L100 100Z");
        line.bend(2, 0.5, Vec2::new(5.0, 5.0));
        let points: Vec<_> = line.anchors.iter().map(|anchor| anchor.point).collect();
        let expected = [(5.0, 5.0), (100.0, 0.0), (105.0, 105.0)];
        assert_eq!(points, expected.map(Point::from));
    }

    #[test]
    fn a_new_point_does_not_change_the_shape() {
        for (path, index) in [
            ("M0 0C0 80 100 50 100 0", 0),
            ("M0 0L100 50", 0),
            ("M0 0L100 0C100 80 0 60 0 0Z", 1),
        ] {
            let old = contour(path);
            let mut new = old.clone();
            assert_eq!(new.insert(index, 0.3), Some(index + 1));
            assert_eq!(new.anchors.len(), old.anchors.len() + 1);
            for step in 0..=20 {
                let t = f64::from(step) / 20.0;
                let on_new = match t <= 0.3 {
                    true => place_on(&new, index, t / 0.3),
                    false => place_on(&new, index + 1, (t - 0.3) / 0.7),
                };
                let distance = place_on(&old, index, t).unwrap().distance(on_new.unwrap());
                assert!(distance < 1e-9, "{path} at {t}: {distance}");
            }
        }
    }

    #[test]
    fn ends_are_joined_in_the_direction_of_the_first() {
        for (path, first, second, expected) in [
            // End to start, end to end, start to start and start to end.
            (
                "M0 0L10 0M20 0L30 0",
                (0, 1),
                (1, 0),
                "M0,0 L10,0 L20,0 L30,0",
            ),
            (
                "M0 0L10 0M30 0L20 0",
                (0, 1),
                (1, 1),
                "M0,0 L10,0 L20,0 L30,0",
            ),
            (
                "M10 0L0 0M20 0L30 0",
                (0, 0),
                (1, 0),
                "M30,0 L20,0 L10,0 L0,0",
            ),
            (
                "M10 0L0 0M30 0L20 0",
                (0, 0),
                (1, 1),
                "M30,0 L20,0 L10,0 L0,0",
            ),
            // In the same place, with a curve on each side.
            (
                "M0 0C1 1 9 9 10 0M20 0C19 5 12 6 10 0",
                (0, 1),
                (1, 1),
                "M0,0 C1,1 9,9 10,0 C12,6 19,5 20,0",
            ),
            // Both ends of one line.
            ("M0 0L10 0L10 10", (0, 0), (0, 2), "M0,0 L10,0 L10,10 Z"),
        ] {
            let mut all = contours(&BezPath::from_svg(path).unwrap());
            assert!(join(&mut all, first, second), "{path}");
            assert_eq!(crate::path(&all).to_svg(), expected, "{path}");
        }
        let mut closed = contours(&BezPath::from_svg("M0 0L10 0L10 10ZM20 0L30 0").unwrap());
        assert!(!join(&mut closed, (0, 0), (1, 0)));
    }

    #[test]
    fn a_corner_becomes_smooth_and_back() {
        let mut path = contour("M0 0L30 40L60 0");
        path.toggle_corner(1);
        assert_eq!(path.anchors[1].kind(), AnchorKind::Symmetric);
        assert_eq!(path.anchors[1].after, Vec2::new(50.0 / 3.0, 0.0));
        path.toggle_corner(1);
        assert_eq!(path, contour("M0 0L30 40L60 0"));
        // An end has only one neighbor.
        path.toggle_corner(0);
        assert_eq!(path.anchors[0].kind(), AnchorKind::Corner);
    }
}
