//! Turns shapes and transforms into those of tiny-skia.

use draftnook_doc::LineCap;
use draftnook_doc::kurbo::{Affine, BezPath, PathEl, Point};
use draftnook_scene::SceneItem;
use tiny_skia::{FillRule, Mask, Path, PathBuilder, Pixmap, Transform};

/// tiny-skia panics if an outline is much farther outside of the picture than this.
const MAX_PIXELS: f64 = 1e8;

/// Where this path is, in a mask as large as `picture`.
pub(crate) fn mask_of(
    picture: &Pixmap,
    path: &Path,
    rule: FillRule,
    transform: Transform,
) -> Option<Mask> {
    let mut mask = Mask::new(picture.width(), picture.height())?;
    mask.fill_path(path, rule, true, transform);
    Some(mask)
}

/// How many pixels one unit takes.
pub(crate) fn zoom(transform: Affine) -> f64 {
    transform.determinant().abs().sqrt()
}

pub(crate) fn to_transform(transform: Affine) -> Transform {
    let [a, b, c, d, e, f] = transform.as_coeffs().map(|value| value as f32);
    Transform::from_row(a, b, c, d, e, f)
}

pub(crate) fn cap(cap: LineCap) -> tiny_skia::LineCap {
    match cap {
        LineCap::Butt => tiny_skia::LineCap::Butt,
        LineCap::Round => tiny_skia::LineCap::Round,
        LineCap::Square => tiny_skia::LineCap::Square,
    }
}

pub(crate) fn fill_rule(item: &SceneItem) -> FillRule {
    match item.fill_rule {
        draftnook_doc::FillRule::NonZero => FillRule::Winding,
        draftnook_doc::FillRule::EvenOdd => FillRule::EvenOdd,
    }
}

/// kurbo calculates with f64 and tiny-skia with f32. Transforming first keeps layers
/// sharp that are far away from the origin and zoomed in.
pub(crate) fn outline(shape: &BezPath, transform: Affine) -> Option<Path> {
    let pixel = |point: Point| {
        let point = transform * point;
        let limit = |value: f64| value.clamp(-MAX_PIXELS, MAX_PIXELS) as f32;
        (limit(point.x), limit(point.y))
    };
    let mut path = PathBuilder::new();
    for element in shape.elements() {
        match *element {
            PathEl::MoveTo(to) => {
                let (x, y) = pixel(to);
                path.move_to(x, y);
            }
            PathEl::LineTo(to) => {
                let (x, y) = pixel(to);
                path.line_to(x, y);
            }
            PathEl::QuadTo(control, to) => {
                let ((x1, y1), (x, y)) = (pixel(control), pixel(to));
                path.quad_to(x1, y1, x, y);
            }
            PathEl::CurveTo(first, second, to) => {
                let ((x1, y1), (x2, y2), (x, y)) = (pixel(first), pixel(second), pixel(to));
                path.cubic_to(x1, y1, x2, y2, x, y);
            }
            PathEl::ClosePath => path.close(),
        }
    }
    path.finish()
}
