//! Draws the fills and strokes of a layer.

use draftnook_doc::kurbo::{Affine, Rect, Shape, Size};
use draftnook_doc::{Color, EffectKind, Fill, GradientKind, ImageMode, LineJoin, Paint, Stroke};
use draftnook_scene::{Scene, SceneItem, StrokePart, StrokeShape};
use tiny_skia::{FillRule, FilterQuality, Path, Pattern, Pixmap, SpreadMode, Transform};

use crate::merge::{Merge, draw_apart};
use crate::path::{cap, fill_rule, mask_of, outline, to_transform, zoom};
use crate::{gradient, grain, image, pattern, shadow, visible};

/// The length of a dash and its gap, in pixels.
const MIN_DASHES: f64 = 0.5;

/// Larger strokes would take seconds, and this already covers every picture.
const MAX_STROKE: f64 = 1e5;

pub(crate) fn draw_paint(
    pixmap: &mut Pixmap,
    scene: &Scene,
    item: &SceneItem,
    path: &Path,
    view: Affine,
) {
    // The points are already in pixels, so nothing is left to transform.
    let transform = Transform::identity();
    let extent = view.transform_rect_bbox(item.extent);
    let rule = fill_rule(item);
    let merge = |fill: &Fill| Merge {
        blend: fill.blend,
        ..Merge::ON_TOP
    };
    for fill in item.fills.iter().filter(|fill| fill.visible) {
        if fill.blend.is_normal() {
            draw_fill(pixmap, scene, item, fill, path, view);
            continue;
        }
        draw_apart(pixmap, extent, merge(fill), view, |layer, view| {
            if let Some(path) = outline(item.painted(), view * item.transform) {
                draw_fill(layer, scene, item, fill, &path, view);
            }
        });
    }
    for effect in item.visible_effects() {
        match &effect.kind {
            EffectKind::InnerShadow(shadow) => shadow::inner_shadow(pixmap, item, shadow, view),
            EffectKind::Noise(noise) => {
                draw_apart(pixmap, extent, Merge::ON_TOP, view, |layer, view| {
                    let to_pixels = view * item.transform;
                    grain::noise(layer, noise, to_pixels);
                    if let Some(path) = outline(item.painted(), to_pixels)
                        && let Some(mask) = mask_of(layer, &path, rule, transform)
                    {
                        layer.apply_mask(&mask);
                    }
                });
            }
            _ => {}
        }
    }
    for stroke in item.strokes.iter().filter(|stroke| stroke.fill.visible) {
        let shape = item.stroke_shape(stroke);
        let is_whole = matches!(shape.part, StrokePart::All | StrokePart::Area);
        if is_whole && stroke.fill.blend.is_normal() {
            draw_stroke(pixmap, scene, item, stroke, &shape, view);
            continue;
        }
        draw_apart(pixmap, extent, merge(&stroke.fill), view, |layer, view| {
            draw_stroke(layer, scene, item, stroke, &shape, view);
            if is_whole {
                return;
            }
            if let Some(path) = outline(item.painted(), view * item.transform)
                && let Some(mut mask) = mask_of(layer, &path, rule, transform)
            {
                if shape.part == StrokePart::Outside {
                    mask.invert();
                }
                layer.apply_mask(&mask);
            }
        });
    }
}

/// `path` is the outline of the layer in pixels.
fn draw_fill(
    pixmap: &mut Pixmap,
    scene: &Scene,
    item: &SceneItem,
    fill: &Fill,
    path: &Path,
    view: Affine,
) {
    let transform = Transform::identity();
    let rule = fill_rule(item);
    let place = Place::new(pixmap, item, view);
    with_paint(scene, item, fill, &place, |paint, area| {
        let Some(area) = area.filter(|area| !covers(*area, item)) else {
            pixmap.fill_path(path, paint, rule, transform, None);
            return;
        };
        // The picture is smaller than the layer. Only where both are is something drawn.
        if let Some(area) = outline(&area.to_path(0.1), view * item.transform)
            && let Some(mask) = mask_of(pixmap, path, rule, transform)
        {
            pixmap.fill_path(&area, paint, FillRule::Winding, transform, Some(&mask));
        }
    });
}

fn draw_stroke(
    pixmap: &mut Pixmap,
    scene: &Scene,
    item: &SceneItem,
    stroke: &Stroke,
    shape: &StrokeShape,
    view: Affine,
) {
    let Some(path) = outline(&shape.path, view * item.transform) else {
        return;
    };
    let place = Place::new(pixmap, item, view);
    let transform = Transform::identity();
    if shape.part == StrokePart::Area {
        with_paint(scene, item, &stroke.fill, &place, |paint, _| {
            pixmap.fill_path(&path, paint, FillRule::EvenOdd, transform, None);
        });
        return;
    }
    let scale = zoom(view);
    let width = shape.width * scale;
    // Nobody can see dashes this small, but there would be millions of them.
    let dashes = stroke
        .dashes
        .map(|dashes| [dashes.length * scale, dashes.gap * scale]);
    let dashes = dashes.filter(|[length, gap]| length + gap >= MIN_DASHES);
    let line = tiny_skia::Stroke {
        width: width.min(MAX_STROKE) as f32,
        line_cap: cap(stroke.cap),
        line_join: match stroke.join {
            LineJoin::Miter => tiny_skia::LineJoin::Miter,
            LineJoin::Round => tiny_skia::LineJoin::Round,
            LineJoin::Bevel => tiny_skia::LineJoin::Bevel,
        },
        dash: dashes
            .and_then(|dashes| tiny_skia::StrokeDash::new(dashes.map(|x| x as f32).to_vec(), 0.0)),
        ..Default::default()
    };
    with_paint(scene, item, &stroke.fill, &place, |paint, _| {
        pixmap.stroke_path(&path, paint, &line, transform, None);
    });
}

pub(crate) fn covers(area: Rect, item: &SceneItem) -> bool {
    let shape = item.painted().bounding_box();
    // Rounding errors are not worth a mask.
    let area = area.inflate(1e-6, 1e-6);
    area.union(shape) == area
}

/// Where a layer appears in the picture.
struct Place {
    /// Leads from the page to the pixels.
    view: Affine,
    /// The visible part of what the layer can cover, in whole pixels.
    covered: Rect,
}

impl Place {
    fn new(pixmap: &Pixmap, item: &SceneItem, view: Affine) -> Self {
        let extent = view.transform_rect_bbox(item.extent);
        let covered = extent.intersect(visible(pixmap)).expand();
        Self { view, covered }
    }
}

/// Calls `draw` with the paint, unless it cannot be seen. For a picture that is not
/// repeated, also with the area of the layer that it covers. A closure, because the paint
/// borrows the picture, which is only kept until the end.
fn with_paint(
    scene: &Scene,
    item: &SceneItem,
    fill: &Fill,
    place: &Place,
    draw: impl FnOnce(&tiny_skia::Paint, Option<Rect>),
) {
    let to_pixels = place.view * item.transform;
    let (asset, mode) = match &fill.paint {
        Paint::Solid(color) => {
            if let Some(paint) = solid(*color, fill.opacity) {
                draw(&paint, None);
            }
            return;
        }
        Paint::Gradient(gradient) if gradient.kind == GradientKind::Diamond => {
            let area = place.covered;
            if let Some(picture) = gradient::diamond(gradient, item.size, to_pixels, area) {
                let transform = Affine::translate(area.origin().to_vec2());
                let spread = SpreadMode::Pad;
                draw(
                    &picture_paint(&picture, spread, fill.opacity, transform),
                    None,
                );
            }
            return;
        }
        Paint::Gradient(gradient) => {
            let paint = gradient::paint(gradient, fill.opacity, item.size, to_pixels);
            if let Some(paint) = paint {
                draw(&paint, None);
            }
            return;
        }
        Paint::Pattern {
            source,
            spacing,
            scale,
        } => {
            let size = zoom(to_pixels) * scale;
            let source = scene.patterns.get(source);
            let tile = source.and_then(|source| pattern::tile(source, *spacing, size));
            if let Some((tile, to_source)) = tile {
                let transform = to_pixels * Affine::scale(*scale) * to_source;
                let spread = SpreadMode::Repeat;
                draw(&picture_paint(&tile, spread, fill.opacity, transform), None);
            }
            return;
        }
        Paint::Image { asset, mode } => (*asset, *mode),
    };
    let Some(info) = scene.assets.get(&asset) else {
        return;
    };
    let size = Size::new(info.width.into(), info.height.into());
    let area = mode.area(size, item.size);
    // A flat layer has no room for a picture.
    if area.is_zero_area() || fill.opacity <= 0.0 {
        return;
    }
    let scale = f64::max(area.width() / size.width, area.height() / size.height);
    let scale = scale * zoom(to_pixels);
    let Some(picture) = image::picture(asset, info, scale) else {
        return;
    };
    let transform = to_pixels
        * Affine::translate(area.origin().to_vec2())
        * Affine::scale_non_uniform(
            area.width() / f64::from(picture.width()),
            area.height() / f64::from(picture.height()),
        );
    let is_repeated = matches!(mode, ImageMode::Tile { .. });
    let spread = if is_repeated {
        SpreadMode::Repeat
    } else {
        SpreadMode::Pad
    };
    let paint = picture_paint(&picture, spread, fill.opacity, transform);
    draw(&paint, (!is_repeated).then_some(area));
}

fn picture_paint(
    picture: &Pixmap,
    spread: SpreadMode,
    opacity: f64,
    transform: Affine,
) -> tiny_skia::Paint<'_> {
    tiny_skia::Paint {
        shader: Pattern::new(
            picture.as_ref(),
            spread,
            FilterQuality::Bilinear,
            opacity as f32,
            to_transform(transform),
        ),
        ..Default::default()
    }
}

/// `None` for a color that cannot be seen.
pub(crate) fn solid(color: Color, opacity: f64) -> Option<tiny_skia::Paint<'static>> {
    let color = self::color(color, opacity)?;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color(color);
    (color.alpha() > 0.0).then_some(paint)
}

pub(crate) fn color(color: Color, opacity: f64) -> Option<tiny_skia::Color> {
    let part = |value: f32| value.clamp(0.0, 1.0);
    let alpha = part(color.alpha * opacity as f32);
    let (red, green, blue) = (part(color.red), part(color.green), part(color.blue));
    tiny_skia::Color::from_rgba(red, green, blue, alpha)
}
