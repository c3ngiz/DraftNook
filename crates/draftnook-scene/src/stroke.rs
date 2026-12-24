//! The outline of a stroke: inside, outside or in the middle of the shape.

use std::borrow::Cow;

use draftnook_doc::kurbo::{BezPath, Ellipse, Rect, RoundedRectRadii, Shape, Size};
use draftnook_doc::{
    BoardLayer, BooleanOperation, FillRule, LineCap, LineJoin, Node, NodeKind, Stroke,
    StrokePosition, kurbo,
};
use draftnook_vector::{closed, combine, smooth_corners};

use crate::{SceneItem, TOLERANCE};

/// What matters for the strokes of a layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShapeKind {
    Rectangle(Corners),
    Ellipse,
    /// Has ends, so it has no inside.
    Open,
    Other,
}

/// The corners of a rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corners {
    /// As far as there is room for them.
    pub(crate) radii: RoundedRectRadii,
    pub(crate) smoothing: f64,
}

/// How to draw a stroke.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeShape<'a> {
    pub path: Cow<'a, BezPath>,
    /// The line has half of it on each side of the path.
    pub width: f64,
    pub part: StrokePart,
}

/// Which part of the line remains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokePart {
    All,
    /// Only what is inside of the shape of the layer.
    Inside,
    Outside,
    /// There is no line. The path itself surrounds the stroke, with the even-odd rule.
    Area,
}

impl Corners {
    pub(crate) fn of(node: &Node) -> Self {
        let [top_left, top_right, bottom_right, bottom_left] = node.corner_radii;
        let radii = RoundedRectRadii::new(top_left, top_right, bottom_right, bottom_left);
        Self {
            radii: node.size.to_rounded_rect(radii).radii(),
            smoothing: node.corner_smoothing,
        }
    }

    /// `None` if the corners differ, or if they are smooth.
    pub fn even_radius(self) -> Option<f64> {
        self.radii
            .as_single_radius()
            .filter(|_| self.smoothing == 0.0)
    }

    pub(crate) fn path(self, rect: Rect) -> BezPath {
        let radii = self.radii;
        if self.smoothing == 0.0 {
            return rect.to_rounded_rect(radii).to_path(TOLERANCE);
        }
        let radii = [
            radii.top_left,
            radii.top_right,
            radii.bottom_right,
            radii.bottom_left,
        ];
        smooth_corners(rect, radii, self.smoothing)
    }
}

impl ShapeKind {
    pub(crate) fn of(node: &Node, path: &BezPath) -> Self {
        match &node.kind {
            NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Rectangle => {
                Self::Rectangle(Corners::of(node))
            }
            kind if *kind == NodeKind::FULL_ELLIPSE => Self::Ellipse,
            NodeKind::Line { .. } | NodeKind::Board(BoardLayer::Connector(_)) => Self::Open,
            NodeKind::Path(_) if closed(path) != *path => Self::Open,
            _ => Self::Other,
        }
    }

    /// How much of the stroke lies outside of the shape.
    pub(crate) fn outwards(self, stroke: &Stroke) -> f64 {
        let width = match (self, stroke.sides) {
            (Self::Rectangle(_), Some(sides)) => sides.into_iter().fold(0.0, f64::max),
            _ => stroke.width,
        };
        match stroke.position {
            StrokePosition::Inside if self != Self::Open => 0.0,
            StrokePosition::Outside if self != Self::Open => width,
            _ => width / 2.0,
        }
    }
}

impl SceneItem {
    pub fn stroke_shape(&self, stroke: &Stroke) -> StrokeShape<'_> {
        if let (ShapeKind::Rectangle(corners), Some(sides)) = (self.kind, stroke.sides) {
            return StrokeShape {
                path: Cow::Owned(self.ring(corners, sides, stroke.position)),
                width: 0.0,
                part: StrokePart::Area,
            };
        }
        let width = stroke.width;
        let path = Cow::Borrowed(self.painted());
        let (outwards, part) = match stroke.position {
            _ if self.kind == ShapeKind::Open => (0.0, StrokePart::All),
            StrokePosition::Center => (0.0, StrokePart::All),
            StrokePosition::Inside => (-width / 2.0, StrokePart::Inside),
            StrokePosition::Outside => (width / 2.0, StrokePart::Outside),
        };
        if part == StrokePart::All {
            return StrokeShape { path, width, part };
        }
        if let Some(path) = self.grown(outwards, stroke.join) {
            return StrokeShape {
                path: Cow::Owned(path),
                width,
                part: StrokePart::All,
            };
        }
        // The other half is cut away.
        StrokeShape {
            path,
            width: 2.0 * width,
            part,
        }
    }

    /// The area that a stroke covers, for the non-zero fill rule. `None` if a part of it
    /// cannot be cut away.
    pub fn stroke_area(&self, stroke: &Stroke) -> Option<BezPath> {
        let shape = self.stroke_shape(stroke);
        if shape.part == StrokePart::Area {
            let ring = (shape.path.into_owned(), FillRule::EvenOdd);
            return combine(BooleanOperation::Union, &[ring]);
        }
        let mut style = kurbo::Stroke::new(shape.width)
            .with_caps(match stroke.cap {
                LineCap::Butt => kurbo::Cap::Butt,
                LineCap::Round => kurbo::Cap::Round,
                LineCap::Square => kurbo::Cap::Square,
            })
            .with_join(match stroke.join {
                LineJoin::Miter => kurbo::Join::Miter,
                LineJoin::Round => kurbo::Join::Round,
                LineJoin::Bevel => kurbo::Join::Bevel,
            });
        if let Some(dashes) = stroke.dashes {
            style = style.with_dashes(0.0, [dashes.length, dashes.gap]);
        }
        let options = kurbo::StrokeOpts::default();
        let area = kurbo::stroke(shape.path.iter(), &style, &options, TOLERANCE);
        let area = (closed(&area), FillRule::NonZero);
        let cut = match shape.part {
            StrokePart::Inside => BooleanOperation::Intersect,
            StrokePart::Outside => BooleanOperation::Subtract,
            // Without overlapping parts, the points are easier to edit.
            StrokePart::All | StrokePart::Area => {
                let single = combine(BooleanOperation::Union, std::slice::from_ref(&area));
                return Some(single.unwrap_or(area.0));
            }
        };
        combine(cut, &[area, (closed(self.painted()), self.fill_rule)])
    }

    /// The shape with an equal distance to the real one on all sides, if that is easy to
    /// tell. This is faster and sharper than cutting something away.
    pub fn grown(&self, distance: f64, join: LineJoin) -> Option<BezPath> {
        let rect = self.size.to_rect().inflate(distance, distance);
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return None;
        }
        match self.kind {
            // Corners that are cut off in another way cannot be described by a radius.
            ShapeKind::Rectangle(corners) if join == LineJoin::Miter => {
                Some(rounded(rect, corners, [distance; 4]))
            }
            // Only almost right for long ellipses, but nobody sees that for thin lines.
            ShapeKind::Ellipse if distance.abs() < rect.width().min(rect.height()) / 8.0 => {
                Some(Ellipse::from_rect(rect).to_path(TOLERANCE))
            }
            _ => None,
        }
    }

    /// Between two rectangles, whose distance is different on each side.
    fn ring(&self, shape: Corners, sides: [f64; 4], position: StrokePosition) -> BezPath {
        let outwards = match position {
            StrokePosition::Inside => 0.0,
            StrokePosition::Center => 0.5,
            StrokePosition::Outside => 1.0,
        };
        let edge = |share: f64| {
            let [top, right, bottom, left] = sides.map(|side| side * share);
            let Size { width, height } = self.size;
            let rect = Rect::new(-left, -top, width + right, height + bottom);
            // The larger of both sides, so that the corners never cross each other.
            let larger = |a: f64, b: f64| if share > 0.0 { a.max(b) } else { a.min(b) };
            let corners = [
                larger(left, top),
                larger(top, right),
                larger(right, bottom),
                larger(bottom, left),
            ];
            (rect, corners)
        };
        let (rect, corners) = edge(outwards);
        let mut ring = rounded(rect, shape, corners);
        let (rect, corners) = edge(outwards - 1.0);
        if rect.width() > 0.0 && rect.height() > 0.0 {
            ring.extend(rounded(rect, shape, corners));
        }
        ring
    }

    /// How far the strokes reach beyond straight parts of the shape.
    pub fn outwards(&self) -> f64 {
        let strokes = self.strokes.iter().filter(|stroke| stroke.fill.visible);
        strokes
            .map(|stroke| self.kind.outwards(stroke))
            .fold(0.0, f64::max)
    }

    /// How far strokes reach beyond the shape. Sharp corners reach up to four times as
    /// far as straight parts.
    pub(crate) fn stroke_reach(kind: ShapeKind, strokes: &[Stroke]) -> f64 {
        let reach = strokes.iter().map(|stroke| 4.0 * kind.outwards(stroke));
        reach.fold(0.0, f64::max)
    }
}

/// Sharp corners stay sharp. The radius of the others changes by the values of `grow`,
/// clockwise from the top left.
fn rounded(rect: Rect, corners: Corners, grow: [f64; 4]) -> BezPath {
    let Corners { radii, smoothing } = corners;
    let grown = |radius: f64, by: f64| match radius > 0.0 {
        true => (radius + by).max(0.0),
        false => 0.0,
    };
    let radii = RoundedRectRadii::new(
        grown(radii.top_left, grow[0]),
        grown(radii.top_right, grow[1]),
        grown(radii.bottom_right, grow[2]),
        grown(radii.bottom_left, grow[3]),
    );
    Corners { radii, smoothing }.path(rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, Document, Parent};

    fn bounds(position: StrokePosition, width: f64) -> (Rect, StrokePart) {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let rect = Rect::new(0.0, 0.0, 20.0, 10.0);
        let mut node = Node::rectangle(Parent::Page(page), "Rectangle", rect, Color::hex(0));
        node.strokes = vec![Stroke {
            position,
            ..Stroke::solid(Color::hex(0), width)
        }];
        document.add_node(node);
        let scene = crate::build(&document, page, &draftnook_text::Fonts::new());
        let shape = scene.items[0].stroke_shape(&scene.items[0].strokes[0]);
        let half = shape.width / 2.0;
        (shape.path.bounding_box().inflate(half, half), shape.part)
    }

    #[test]
    fn strokes_of_rectangles_lie_exactly_on_their_side() {
        use StrokePosition::{Center, Inside, Outside};
        let (inside, outside) = (
            Rect::new(0.0, 0.0, 20.0, 10.0),
            Rect::new(-2.0, -2.0, 22.0, 12.0),
        );
        assert_eq!(bounds(Inside, 2.0), (inside, StrokePart::All));
        assert_eq!(bounds(Center, 2.0).0, inside.inflate(1.0, 1.0));
        assert_eq!(bounds(Outside, 2.0), (outside, StrokePart::All));
        // Wider than the layer has room for.
        assert_eq!(bounds(Inside, 12.0).1, StrokePart::Inside);
    }
}
