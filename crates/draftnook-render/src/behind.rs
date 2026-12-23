//! What a layer does with the picture behind it: background blur and glass.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use draftnook_doc::kurbo::{Affine, Line, Point, Rect, Shape, Vec2};
use draftnook_doc::{Blur, EffectKind, Glass};
use draftnook_scene::SceneItem;
use tiny_skia::{Mask, Path, Pixmap, PixmapPaint, Transform};

use crate::blur::{Outside, blurred_part, reach};
use crate::cache::Cache;
use crate::merge::draw_cut;
use crate::{fill_rule, glass, outline, visible};

/// The finished pictures, by a hash of the pixels behind the layer and of the effect. So
/// nobody has to know when something behind the layer changes.
static CACHE: Mutex<Cache<u64, Arc<Pixmap>>> = Mutex::new(Cache::new(200_000_000));

/// Has to be called before the layer itself is drawn. Changes only what is already in the
/// picture, inside of the shape of the layer.
pub fn draw_behind(pixmap: &mut Pixmap, item: &SceneItem, view: Affine) {
    let effects = item.effects.iter().filter(|effect| effect.visible);
    let blurs = effects.filter_map(|effect| match effect.kind {
        EffectKind::BackgroundBlur(blur) if blur.blur > 0.0 => Some((blur, None)),
        EffectKind::Glass(glass) => {
            let bends = glass.strength > 0.0 && glass.depth > 0.0;
            Some((glass.blur, bends.then_some(glass)))
        }
        _ => None,
    });
    for (blur, glass) in blurs {
        let Some(path) = outline(item.painted(), view * item.transform) else {
            return;
        };
        let shape = (view * item.transform).transform_rect_bbox(item.painted().bounding_box());
        let area = shape.intersect(visible(pixmap));
        let scale = view.determinant().abs().sqrt();
        let reach = reach(blur.deviation() * scale);
        let around = area.inflate(reach, reach);
        let around = around.intersect(visible(pixmap)).expand();
        let changed = Changed {
            item,
            path: &path,
            around,
            deviation: blur.deviation() * scale,
            line: blur_line(item, &blur, view),
            glass,
            scale,
        };
        let Some(picture) = changed.picture(pixmap) else {
            continue;
        };
        draw_cut(pixmap, area, view, |layer, layer_view| {
            // The part starts at a whole pixel.
            let offset = (layer_view * view.inverse()).translation().round();
            let place = around.origin() + offset;
            let (x, y) = (place.x as i32, place.y as i32);
            let paint = PixmapPaint {
                blend_mode: tiny_skia::BlendMode::Source,
                ..Default::default()
            };
            let picture = Pixmap::as_ref(&picture);
            layer.draw_pixmap(x, y, picture, &paint, Transform::identity(), None);
            let mut mask = Mask::new(layer.width(), layer.height())?;
            let to_layer = Transform::from_translate(offset.x as f32, offset.y as f32);
            mask.fill_path(&path, fill_rule(item), true, to_layer);
            for value in mask.data_mut() {
                *value = (f64::from(*value) * item.opacity).round() as u8;
            }
            Some(mask)
        });
    }
}

/// Where a progressive blur starts and ends, in pixels.
pub fn blur_line(item: &SceneItem, blur: &Blur, view: Affine) -> Option<Line> {
    let progress = blur.progress?;
    let size = item.size;
    let place = view * item.transform * Affine::scale_non_uniform(size.width, size.height);
    Some(Line::new(place * progress.start, place * progress.end))
}

/// Everything that decides about the new picture.
struct Changed<'a> {
    item: &'a SceneItem,
    /// The layer in pixels.
    path: &'a Path,
    around: Rect,
    deviation: f64,
    line: Option<Line>,
    glass: Option<Glass>,
    scale: f64,
}

impl Changed<'_> {
    fn picture(&self, pixmap: &Pixmap) -> Option<Arc<Pixmap>> {
        let key = self.key(pixmap);
        // Another thread that crashed cannot leave a wrong picture behind.
        let cache = || CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(picture) = cache().get(key) {
            return Some(picture);
        }
        let (around, deviation) = (self.around, self.deviation);
        let mut picture = blurred_part(pixmap, around, deviation, self.line, Outside::Unknown)?;
        if let Some(glass) = &self.glass {
            let shape = (self.path, fill_rule(self.item));
            picture = glass::bend(&picture, around, shape, glass, self.scale)?;
        }
        let picture = Arc::new(picture);
        cache().insert(key, Arc::clone(&picture), picture.data().len());
        Some(picture)
    }

    fn key(&self, pixmap: &Pixmap) -> u64 {
        let around = self.around;
        let mut hasher = DefaultHasher::new();
        // While panning, places in the picture can differ by an error of the calculation.
        let mut place = |x: f64, y: f64| {
            let point = Point::new(x, y) - around.origin();
            let Vec2 { x, y } = (point * 64.0).round();
            (x as i64, y as i64).hash(&mut hasher);
        };
        if let Some(line) = self.line {
            place(line.p0.x, line.p0.y);
            place(line.p1.x, line.p1.y);
        }
        if self.glass.is_some() {
            for point in self.path.points() {
                place(point.x.into(), point.y.into());
            }
            (fill_rule(self.item) == tiny_skia::FillRule::EvenOdd).hash(&mut hasher);
        }
        self.line.is_some().hash(&mut hasher);
        let glass = self
            .glass
            .map(|glass| [glass.depth, glass.strength, glass.angle].map(f64::to_bits));
        (glass, self.deviation.to_bits(), self.scale.to_bits()).hash(&mut hasher);
        (around.width() as u32, around.height() as u32).hash(&mut hasher);

        // Much faster than the hasher, which has to protect against attacks.
        let (left, right) = (4 * around.x0 as usize, 4 * around.x1 as usize);
        let rows = pixmap.data().chunks_exact(4 * pixmap.width() as usize);
        let rows = rows.take(around.y1 as usize).skip(around.y0 as usize);
        let mut hash = 0_u64;
        for row in rows {
            let (pairs, rest) = row[left..right].as_chunks::<8>();
            let last = rest.iter().fold(0, |sum, byte| sum << 8 | u64::from(*byte));
            for value in pairs
                .iter()
                .map(|pair| u64::from_le_bytes(*pair))
                .chain([last])
            {
                hash = (hash.rotate_left(23) ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            }
        }
        hash.hash(&mut hasher);
        hasher.finish()
    }
}
