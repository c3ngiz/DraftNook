//! The curves of a path, and their text in a file.

use kurbo::{Affine, BezPath, PathEl, Size};
use serde::{Deserialize, Serialize};

use crate::node::is_length;

/// A free shape made of lines and curves. It can have several parts, and holes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    #[serde(with = "svg_path")]
    pub path: BezPath,
    /// The size of the layer for which the path was drawn. A layer of another size
    /// stretches it, so resizing never changes the path itself.
    pub size: Size,
    pub fill_rule: FillRule,
}

/// Decides which areas are inside when parts of an outline overlap. Follow a straight line
/// from the area to the outside and look at each part of the outline that it crosses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FillRule {
    /// Inside, unless equally many cross from the left and from the right.
    #[default]
    NonZero,
    /// Inside, if their number is odd.
    EvenOdd,
}

impl Outline {
    pub fn stretched(&self, size: Size) -> BezPath {
        // A straight line has no width or no height, and nothing to stretch there.
        let factor = |new: f64, old: f64| if old > 0.0 { new / old } else { 1.0 };
        let x = factor(size.width, self.size.width);
        let y = factor(size.height, self.size.height);
        Affine::scale_non_uniform(x, y) * &self.path
    }

    pub(crate) fn is_valid(&self) -> bool {
        let is_valid = |element: &PathEl| {
            let points = match *element {
                PathEl::MoveTo(a) | PathEl::LineTo(a) => [a; 3],
                PathEl::QuadTo(a, b) => [a, b, b],
                PathEl::CurveTo(a, b, c) => [a, b, c],
                PathEl::ClosePath => return true,
            };
            let is_near = |value: f64| is_length(value.abs());
            points
                .iter()
                .all(|point| is_near(point.x) && is_near(point.y))
        };
        // Very different sizes would stretch the path out of the allowed range.
        let is_size = |length: f64| length == 0.0 || (0.001..).contains(&length);
        self.path.elements().iter().all(is_valid)
            && is_length(self.size.width)
            && is_length(self.size.height)
            && is_size(self.size.width)
            && is_size(self.size.height)
    }
}

/// Saves a path as SVG does it: `M0 0L10 0`. That is short, and many programs know it.
mod svg_path {
    use kurbo::BezPath;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(path: &BezPath, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&path.to_svg())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BezPath, D::Error> {
        let text = String::deserialize(deserializer)?;
        BezPath::from_svg(&text).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{ParamCurve, Point, Shape};

    fn outline(path: &str) -> Outline {
        Outline {
            path: BezPath::from_svg(path).unwrap(),
            size: Size::new(10.0, 10.0),
            fill_rule: FillRule::NonZero,
        }
    }

    #[test]
    fn a_path_is_saved_as_text_without_losing_anything() {
        let mut outline = outline("M0 0L10 0C10 5 5 10 0.1 10ZM2 2Q3 3 4 2");
        outline
            .path
            .line_to((1.0 / 3.0, -std::f64::consts::PI * 1e-9));
        let json = serde_json::to_string(&outline).unwrap();
        assert!(json.contains("\"M0,0 L10,0 "), "{json}");
        assert_eq!(serde_json::from_str::<Outline>(&json).unwrap(), outline);
    }

    #[test]
    fn a_path_is_stretched_to_the_size_of_the_layer() {
        let path = outline("M0 0L10 10").stretched(Size::new(20.0, 5.0));
        assert_eq!(path.bounding_box().max_x(), 20.0);
        assert_eq!(path.bounding_box().max_y(), 5.0);
        let mut flat = outline("M0 0L10 0");
        flat.size.height = 0.0;
        let path = flat.stretched(Size::new(20.0, 5.0));
        assert_eq!(path.segments().last().unwrap().end(), Point::new(20.0, 0.0));
    }

    #[test]
    fn unusable_paths_are_refused() {
        assert!(outline("M0 0L10 10").is_valid());
        assert!(outline("").is_valid());
        assert!(!outline("M0 0L1e9 10").is_valid());
        let mut tiny = outline("M0 0L10 10");
        tiny.size.width = 1e-12;
        assert!(!tiny.is_valid());
    }
}
