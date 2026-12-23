//! Changes of a path that keep it smooth where it was smooth.

use draftnook_doc::kurbo::{CubicBez, Line, ParamCurveNearest, PathSeg, Point, Vec2};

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

    /// Makes a corner smooth, and everything else a corner. Handles of a smooth point run
    /// in the direction from the last to the next anchor.
    pub fn toggle_corner(&mut self, index: usize) {
        let Some(anchor) = self.anchors.get(index).copied() else {
            return;
        };
        let place = |index: Option<usize>| Some(self.anchors.get(index?)?.point);
        let (previous, next) = (place(self.previous(index)), place(self.next(index)));
        let has_handles = Side::BOTH
            .iter()
            .any(|side| anchor.handle(*side) != Vec2::ZERO);
        let mut new = Anchor::corner(anchor.point);
        if !has_handles
            && let (Some(previous), Some(next)) = (previous, next)
            && previous.distance(next) > ACCURACY
        {
            let direction = (next - previous).normalize();
            new.before = direction * (-anchor.point.distance(previous) / 3.0);
            new.after = direction * (anchor.point.distance(next) / 3.0);
        }
        self.anchors[index] = new;
    }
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
