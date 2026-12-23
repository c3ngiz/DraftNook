//! A path in the form in which people edit it: points with handles.
//!
//! Files and drawing use a `BezPath`, a list of curves where the handles beside a point
//! belong to two different curves. Here, they belong to the point. Both forms describe the
//! same shape, so only the `BezPath` is saved.

use draftnook_doc::kurbo::{BezPath, PathEl, Point, Vec2};

/// Two places that are closer than this are the same, in units of the layer.
pub(crate) const NEAR: f64 = 1e-6;

/// A point of a path, with its two handles.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Anchor {
    pub point: Point,
    /// How far the handle toward the anchor before is from the point. Without a handle,
    /// this is zero.
    pub before: Vec2,
    /// The same toward the next anchor.
    pub after: Vec2,
}

/// Follows from the handles, so it can never contradict them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorKind {
    Corner,
    /// The handles point in opposite directions, so there is no bend.
    Smooth,
    /// Like `Smooth`, with handles of the same length.
    Symmetric,
}

/// One line without a gap. A path can have several, for example for a hole.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Contour {
    pub anchors: Vec<Anchor>,
    /// Whether the last anchor is connected with the first one.
    pub is_closed: bool,
}

impl Anchor {
    pub fn corner(point: Point) -> Self {
        Self {
            point,
            ..Self::default()
        }
    }

    pub fn kind(&self) -> AnchorKind {
        let (before, after) = (self.before.hypot(), self.after.hypot());
        if before <= NEAR || after <= NEAR {
            return AnchorKind::Corner;
        }
        // Zero if both handles have the same direction, without the sign.
        let sine = self.before.cross(self.after) / (before * after);
        // Icons from other programs are rounded, and nobody sees a bend of half a degree.
        if sine.abs() > 1e-2 || self.before.dot(self.after) > 0.0 {
            return AnchorKind::Corner;
        }
        match (before - after).abs() <= 1e-3 * before.max(after) {
            true => AnchorKind::Symmetric,
            false => AnchorKind::Smooth,
        }
    }
}

/// The points and handles of a path. Lines and curves of both kinds keep their shape.
pub fn contours(path: &BezPath) -> Vec<Contour> {
    let mut contours: Vec<Contour> = vec![];
    for element in path {
        if let PathEl::MoveTo(point) = element {
            contours.push(Contour {
                anchors: vec![Anchor::corner(point)],
                is_closed: false,
            });
            continue;
        }
        // After closing, a path can go on from where it started.
        let start = contours.last().filter(|contour| contour.is_closed);
        let start = start.and_then(|contour| contour.anchors.first());
        if let Some(start) = start.filter(|_| element != PathEl::ClosePath) {
            contours.push(Contour {
                anchors: vec![Anchor::corner(start.point)],
                is_closed: false,
            });
        }
        let Some(contour) = contours.last_mut() else {
            continue;
        };
        let last = contour.anchors.last().copied().unwrap_or_default().point;
        let (first_handle, second_handle, end) = match element {
            PathEl::LineTo(end) => (last, end, end),
            // A curve with one handle, written with two.
            PathEl::QuadTo(handle, end) => {
                let toward = |from: Point| from + (handle - from) * (2.0 / 3.0);
                (toward(last), toward(end), end)
            }
            PathEl::CurveTo(first, second, end) => (first, second, end),
            PathEl::ClosePath => {
                contour.close();
                continue;
            }
            PathEl::MoveTo(_) => continue,
        };
        if let Some(anchor) = contour.anchors.last_mut() {
            anchor.after = first_handle - last;
        }
        contour.anchors.push(Anchor {
            point: end,
            before: second_handle - end,
            after: Vec2::ZERO,
        });
    }
    contours
}

pub fn path(contours: &[Contour]) -> BezPath {
    let mut path = BezPath::new();
    for contour in contours {
        let Some(first) = contour.anchors.first() else {
            continue;
        };
        path.move_to(first.point);
        for pair in contour.anchors.windows(2) {
            connect(&mut path, &pair[0], &pair[1]);
        }
        if let Some(last) = contour.anchors.last().filter(|_| contour.is_closed) {
            if !is_line(last, first) {
                connect(&mut path, last, first);
            }
            path.close_path();
        }
    }
    path
}

pub(crate) fn is_line(from: &Anchor, to: &Anchor) -> bool {
    from.after == Vec2::ZERO && to.before == Vec2::ZERO
}

fn connect(path: &mut BezPath, from: &Anchor, to: &Anchor) {
    match is_line(from, to) {
        true => path.line_to(to.point),
        false => path.curve_to(from.point + from.after, to.point + to.before, to.point),
    }
}

impl Contour {
    /// Connects the end with the start. If both are in the same place, they become one.
    pub fn close(&mut self) {
        self.is_closed = true;
        if let [first, .., last] = &mut self.anchors[..]
            && first.point.distance(last.point) <= NEAR
        {
            first.before = last.before;
            self.anchors.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swash::scale::ScaleContext;
    use swash::zeno::{Command, PathData};

    /// The shapes of the first icons in the font of Lucide.
    fn icons(count: usize) -> Vec<BezPath> {
        let font = swash::FontRef::from_index(lucide_icons::LUCIDE_FONT_BYTES, 0).unwrap();
        let mut context = ScaleContext::new();
        let mut scaler = context.builder(font).size(24.0).build();
        let outlines = (1..).filter_map(|glyph| scaler.scale_outline(glyph));
        let paths = outlines.map(|outline| {
            let mut path = BezPath::new();
            let point = |x: f32, y: f32| Point::new(x.into(), y.into());
            for command in outline.path().commands() {
                match command {
                    Command::MoveTo(end) => path.move_to(point(end.x, end.y)),
                    Command::LineTo(end) => path.line_to(point(end.x, end.y)),
                    Command::QuadTo(a, end) => path.quad_to(point(a.x, a.y), point(end.x, end.y)),
                    Command::CurveTo(a, b, end) => {
                        path.curve_to(point(a.x, a.y), point(b.x, b.y), point(end.x, end.y));
                    }
                    Command::Close => path.close_path(),
                }
            }
            path
        });
        let paths = paths.filter(|path| !path.elements().is_empty());
        paths.take(count).collect()
    }

    /// Points along the path, to compare two of them that are written differently.
    fn samples(path: &BezPath) -> Vec<Point> {
        use draftnook_doc::kurbo::ParamCurve;
        let is_real = |segment: &draftnook_doc::kurbo::PathSeg| {
            segment.start().distance(segment.end()) > NEAR
        };
        let segments = path.segments().filter(is_real);
        let points = segments.flat_map(|segment| [0.0, 0.3, 0.7].map(|t| segment.eval(t)));
        points.collect()
    }

    #[test]
    fn fifty_icons_keep_their_shape() {
        let icons = icons(50);
        assert_eq!(icons.len(), 50);
        for icon in icons {
            let contours = contours(&icon);
            let back = path(&contours);
            let (old, new) = (samples(&icon), samples(&back));
            assert_eq!(old.len(), new.len());
            assert!(old.iter().zip(new).all(|(a, b)| a.distance(b) < 1e-9));
            // From now on, even the way of writing stays.
            assert_eq!(self::contours(&back).len(), contours.len());
            assert_eq!(
                path(&self::contours(&back)).elements().len(),
                back.elements().len()
            );
        }
    }

    #[test]
    fn all_ways_to_end_a_path_are_understood() {
        for (text, anchors, is_closed) in [
            ("M0 0L10 0L10 10", 3, false),
            ("M0 0L10 0L10 10Z", 3, true),
            ("M0 0L10 0L10 10L0 0Z", 3, true),
            ("M0 0C0 5 5 10 10 10C10 5 5 0 0 0Z", 2, true),
            ("M0 0", 1, false),
        ] {
            let contours = contours(&BezPath::from_svg(text).unwrap());
            assert_eq!(contours.len(), 1, "{text}");
            assert_eq!(contours[0].anchors.len(), anchors, "{text}");
            assert_eq!(contours[0].is_closed, is_closed, "{text}");
        }
        let mut two = BezPath::from_svg("M0 0L10 0L10 10Z").unwrap();
        two.line_to((5.0, 5.0));
        let contours = contours(&two);
        assert_eq!(contours[1].anchors[0].point, Point::ZERO);
        assert_eq!(contours[1].anchors[1].point, Point::new(5.0, 5.0));
    }

    #[test]
    fn the_handles_tell_the_kind() {
        for (before, after, kind) in [
            ((0.0, 0.0), (0.0, 0.0), AnchorKind::Corner),
            ((-5.0, 0.0), (0.0, 0.0), AnchorKind::Corner),
            ((-5.0, 0.0), (0.0, 5.0), AnchorKind::Corner),
            ((5.0, 0.0), (5.0, 0.0), AnchorKind::Corner),
            ((-5.0, 0.0), (9.0, 0.0), AnchorKind::Smooth),
            ((-3.0, 4.0), (3.0, -4.0), AnchorKind::Symmetric),
        ] {
            let anchor = Anchor {
                point: Point::ZERO,
                before: before.into(),
                after: after.into(),
            };
            assert_eq!(anchor.kind(), kind, "{before:?} {after:?}");
        }
    }
}
