//! Draws shadows: the shape of a layer as a mask, blurred, in one color.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use draftnook_doc::kurbo::{Affine, Rect, Shape, Vec2};
use draftnook_doc::{Fill, GradientStop, LineJoin, Paint, Shadow};
use draftnook_scene::{Scene, SceneItem, ShapeKind};
use tiny_skia::{ColorU8, FillRule, FilterQuality, Mask, MaskType, Pixmap, PixmapPaint, Transform};

use crate::blur::blur;
use crate::cache::Cache;
use crate::{cap, draw_content, fill_rule, outline, visible};

/// From here on, the blur is calculated with fewer pixels. Nobody can see that, because
/// nothing in the result is smaller than the deviation.
const MAX_DEVIATION: f64 = 8.0;

/// The finished shadows, by a hash of everything they are made of. That includes the
/// mask before the blur, so nobody has to know when a shadow changes.
static CACHE: Mutex<Cache<u64, Arc<Pixmap>>> = Mutex::new(Cache::new(200_000_000));

/// What casts the shadow of a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Caster {
    /// Its shape, and nothing shines through.
    Opaque,
    /// Its shape. The shadow must not be visible through the layer.
    Transparent,
    /// Everything that is drawn, because the layer itself is not filled.
    Content,
}

impl Caster {
    fn of(item: &SceneItem) -> Self {
        let has_emoji = item
            .text
            .as_ref()
            .is_some_and(|text| !text.colored.is_empty());
        let is_filled = |fill: &&Fill| {
            let has_shape = matches!(fill.paint, Paint::Solid(_) | Paint::Gradient(_));
            fill.visible && has_shape && fill.opacity > 0.0
        };
        let mut fills = item.fills.iter().filter(is_filled).peekable();
        if has_emoji || fills.peek().is_none() {
            return Self::Content;
        }
        let is_opaque = |stop: &GradientStop| stop.color.alpha >= 1.0;
        let covers = |fill: &Fill| match &fill.paint {
            Paint::Solid(color) => color.alpha * fill.opacity as f32 >= 1.0,
            Paint::Gradient(gradient) => {
                fill.opacity >= 1.0 && gradient.stops.iter().all(is_opaque)
            }
            _ => false,
        };
        match fills.any(covers) {
            true => Self::Opaque,
            false => Self::Transparent,
        }
    }
}

/// Has to be drawn before the layer itself.
pub fn drop_shadow(
    pixmap: &mut Pixmap,
    scene: &Scene,
    index: usize,
    shadow: &Shadow,
    view: Affine,
) {
    let item = &scene.items[index];
    let caster = Caster::of(item);
    let outwards = item.outwards();
    let extent = match caster {
        Caster::Content => item.extent,
        _ => {
            let grow = outwards + shadow.spread.max(0.0);
            let shape = item.painted().bounding_box().inflate(grow, grow);
            item.transform.transform_rect_bbox(shape)
        }
    };
    let offset = offset(item, shadow);
    let view = view * Affine::translate(offset);
    let blurred = blurred(
        pixmap,
        extent,
        (shadow, false),
        view,
        |view, width, height| {
            if caster != Caster::Content {
                return shape(item, outwards + shadow.spread, view, width, height);
            }
            let mut content = Pixmap::new(width, height)?;
            draw_content(&mut content, scene, index, item, view);
            Some(Mask::from_pixmap(content.as_ref(), MaskType::Alpha))
        },
    );
    let Some((picture, x, y)) = blurred else {
        return;
    };
    let hole = (caster == Caster::Transparent).then(|| {
        let view = view * Affine::translate(-offset);
        let mut mask = shape(item, outwards, view, pixmap.width(), pixmap.height())?;
        mask.invert();
        Some(mask)
    });
    match hole.flatten() {
        Some(hole) => {
            let (paint, transform) = (PixmapPaint::default(), Transform::identity());
            let picture = Pixmap::as_ref(&picture);
            pixmap.draw_pixmap(x, y, picture, &paint, transform, Some(&hole));
        }
        None => stamp(pixmap, &picture, x, y),
    }
}

/// Belongs in front of the fills and behind the strokes.
pub fn inner_shadow(pixmap: &mut Pixmap, item: &SceneItem, shadow: &Shadow, view: Affine) {
    let extent = item
        .transform
        .transform_rect_bbox(item.painted().bounding_box());
    let offset = offset(item, shadow);
    let moved = view * Affine::translate(offset);
    // The shadow of everything around a smaller and moved copy of the layer, and only
    // where the layer itself is.
    let draw = |view, width, height| shape(item, -shadow.spread, view, width, height);
    let blurred = blurred(pixmap, extent - offset, (shadow, true), moved, draw);
    let mask = shape(item, 0.0, view, pixmap.width(), pixmap.height());
    if let (Some((picture, x, y)), Some(mask)) = (blurred, mask) {
        let (paint, transform) = (PixmapPaint::default(), Transform::identity());
        let picture = Pixmap::as_ref(&picture);
        pixmap.draw_pixmap(x, y, picture, &paint, transform, Some(&mask));
    }
}

/// On the page.
fn offset(item: &SceneItem, shadow: &Shadow) -> Vec2 {
    (item.transform * shadow.offset.to_point()).to_vec2() - item.transform.translation()
}

/// Puts the picture on top. This is much faster than `draw_pixmap`, which can do more,
/// and shadows cover many pixels.
fn stamp(pixmap: &mut Pixmap, picture: &Pixmap, x: i32, y: i32) {
    let (width, from_width) = (pixmap.width() as i32, picture.width() as i32);
    let (left, right) = (x.max(0), (x + from_width).min(width));
    if left >= right {
        return;
    }
    let range = |start: i32| (4 * start) as usize..(4 * (start + right - left)) as usize;
    let rows = pixmap.data_mut().chunks_exact_mut(4 * width as usize);
    let skipped = 0.max(-y) as usize;
    let from_rows = picture.data().chunks_exact(4 * from_width as usize);
    for (row, from) in rows.skip(y.max(0) as usize).zip(from_rows.skip(skipped)) {
        let (to, _) = row[range(left)].as_chunks_mut::<4>();
        let (from, _) = from[range(left - x)].as_chunks::<4>();
        for (to, from) in to.iter_mut().zip(from) {
            let rest = 255 - u16::from(from[3]);
            for (to, from) in to.iter_mut().zip(from) {
                let below = (u16::from(*to) * rest + 127) / 255;
                *to = from.saturating_add(below as u8);
            }
        }
    }
}

/// Everything within this distance of the layer. A negative one makes it smaller.
fn shape(item: &SceneItem, distance: f64, view: Affine, width: u32, height: u32) -> Option<Mask> {
    let mut mask = Mask::new(width, height)?;
    let transform = Transform::identity();
    let to_pixels = view * item.transform;
    if let Some(path) = item.grown(distance, LineJoin::Miter) {
        mask.fill_path(
            &outline(&path, to_pixels)?,
            FillRule::Winding,
            true,
            transform,
        );
        return Some(mask);
    }
    let path = outline(item.painted(), to_pixels)?;
    mask.fill_path(&path, fill_rule(item), true, transform);
    let line = tiny_skia::Stroke {
        width: (2.0 * distance.abs() * view.determinant().abs().sqrt()) as f32,
        line_join: tiny_skia::LineJoin::Round,
        line_cap: match item.strokes.first() {
            Some(stroke) if item.kind == ShapeKind::Open => cap(stroke.cap),
            _ => tiny_skia::LineCap::Round,
        },
        ..Default::default()
    };
    let Some(edge) = path.stroke(&line, 1.0).filter(|_| distance != 0.0) else {
        return Some(mask);
    };
    if distance > 0.0 {
        mask.fill_path(&edge, FillRule::Winding, true, transform);
    } else {
        let mut hole = Mask::new(width, height)?;
        hole.fill_path(&edge, FillRule::Winding, true, transform);
        for (pixel, hole) in mask.data_mut().iter_mut().zip(hole.data()) {
            *pixel = (*pixel).min(255 - hole);
        }
    }
    Some(mask)
}

/// The finished shadow, and its place in the picture. `extent` is the area on the page
/// that `draw` can cover, or that is needed. Only what matters for the visible part is calculated.
fn blurred(
    pixmap: &Pixmap,
    extent: Rect,
    (shadow, is_inverted): (&Shadow, bool),
    view: Affine,
    draw: impl FnOnce(Affine, u32, u32) -> Option<Mask>,
) -> Option<(Arc<Pixmap>, i32, i32)> {
    let deviation = shadow.deviation() * view.determinant().abs().sqrt();
    let step = (deviation / MAX_DEVIATION).log2().ceil().max(0.0).exp2();
    // Some more pixels, so that the edge is really empty.
    let reach = 3.0 * deviation + 2.0 * step;
    let extent = view.transform_rect_bbox(extent).inflate(reach, reach);
    let visible = visible(pixmap);
    if !extent.overlaps(visible) {
        return None;
    }
    let area = extent.intersect(visible.inflate(reach, reach)).expand();
    let width = (area.width() / step).ceil() as u32;
    let height = (area.height() / step).ceil() as u32;
    let offset = Affine::translate(-area.origin().to_vec2());

    let mask = draw(Affine::scale(1.0 / step) * offset * view, width, height)?;
    let deviation = deviation / step;
    let mut hasher = DefaultHasher::new();
    let color = shadow.color.to_bytes();
    let numbers = (
        is_inverted,
        width,
        step.to_bits(),
        deviation.to_bits(),
        color,
    );
    (mask.data(), numbers).hash(&mut hasher);
    let key = hasher.finish();
    // A crash of another thread leaves the memory in a usable state.
    let cache = || CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let known = cache().get(key);
    let picture = match known {
        Some(picture) => picture,
        None => {
            let mut pixels: Vec<f32> = mask.data().iter().map(|pixel| f32::from(*pixel)).collect();
            blur(&mut pixels, width as usize, deviation);
            if is_inverted {
                pixels.iter_mut().for_each(|pixel| *pixel = 255.0 - *pixel);
            }
            let picture = Arc::new(enlarged(colored(&pixels, width, color)?, step)?);
            cache().insert(key, Arc::clone(&picture), picture.data().len());
            picture
        }
    };
    Some((picture, area.x0 as i32, area.y0 as i32))
}

fn colored(pixels: &[f32], width: u32, [red, green, blue, alpha]: [u8; 4]) -> Option<Pixmap> {
    let mut picture = Pixmap::new(width, pixels.len() as u32 / width)?;
    for (to, from) in picture.pixels_mut().iter_mut().zip(pixels) {
        let alpha = (from * f32::from(alpha) / 255.0).round() as u8;
        *to = ColorU8::from_rgba(red, green, blue, alpha).premultiply();
    }
    Some(picture)
}

fn enlarged(picture: Pixmap, step: f64) -> Option<Pixmap> {
    if step == 1.0 {
        return Some(picture);
    }
    let size = |pixels: u32| (f64::from(pixels) * step) as u32;
    let mut large = Pixmap::new(size(picture.width()), size(picture.height()))?;
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    let transform = Transform::from_scale(step as f32, step as f32);
    large.draw_pixmap(0, 0, picture.as_ref(), &paint, transform, None);
    Some(large)
}
