use std::borrow::Cow;

use draftnook_doc::kurbo::{BezPath, Ellipse, RoundedRectRadii, Shape};
use draftnook_doc::{LineJoin, Node, NodeKind, Stroke, StrokePosition};

use crate::{SceneItem, TOLERANCE, closed};

/// What matters for the strokes of a layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShapeKind {
    /// With the radii of its corners, as far as there is room for them.
    Rectangle(RoundedRectRadii),
    Ellipse,
    /// Has ends, so it has no inside.
    Open,
    Other,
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
}

impl ShapeKind {
    pub(crate) fn of(node: &Node, path: &BezPath) -> Self {
        match &node.kind {
            NodeKind::Frame { .. } | NodeKind::Rectangle => {
                let [top_left, top_right, bottom_right, bottom_left] = node.corner_radii;
                let radii = RoundedRectRadii::new(top_left, top_right, bottom_right, bottom_left);
                Self::Rectangle(node.size.to_rounded_rect(radii).radii())
            }
            kind if *kind == NodeKind::FULL_ELLIPSE => Self::Ellipse,
            NodeKind::Line { .. } => Self::Open,
            NodeKind::Path(_) if closed(path) != *path => Self::Open,
            _ => Self::Other,
        }
    }

    /// How much of the stroke lies outside of the shape.
    pub(crate) fn outwards(self, stroke: &Stroke) -> f64 {
        match stroke.position {
            StrokePosition::Inside if self != Self::Open => 0.0,
            StrokePosition::Outside if self != Self::Open => stroke.width,
            _ => stroke.width / 2.0,
        }
    }
}

impl SceneItem {
    pub fn stroke_shape(&self, stroke: &Stroke) -> StrokeShape<'_> {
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

    /// The shape with an equal distance to the real one on all sides, if that is easy to
    /// tell. This is faster and sharper than cutting something away.
    pub fn grown(&self, distance: f64, join: LineJoin) -> Option<BezPath> {
        let rect = self.size.to_rect().inflate(distance, distance);
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return None;
        }
        match self.kind {
            // Corners that are cut off in another way cannot be described by a radius.
            ShapeKind::Rectangle(radii) if join == LineJoin::Miter => {
                let grow = |radius: f64| {
                    if radius > 0.0 {
                        (radius + distance).max(0.0)
                    } else {
                        0.0
                    }
                };
                let radii = RoundedRectRadii::new(
                    grow(radii.top_left),
                    grow(radii.top_right),
                    grow(radii.bottom_right),
                    grow(radii.bottom_left),
                );
                Some(rect.to_rounded_rect(radii).to_path(TOLERANCE))
            }
            // Only almost right for long ellipses, but nobody sees that for thin lines.
            ShapeKind::Ellipse if distance.abs() < rect.width().min(rect.height()) / 8.0 => {
                Some(Ellipse::from_rect(rect).to_path(TOLERANCE))
            }
            _ => None,
        }
    }

    /// How far strokes reach beyond the shape. Sharp corners reach up to four times as
    /// far as straight parts.
    pub(crate) fn stroke_reach(kind: ShapeKind, strokes: &[Stroke]) -> f64 {
        let reach = strokes.iter().map(|stroke| 4.0 * kind.outwards(stroke));
        reach.fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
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
