//! Puts pictures together.

use draftnook_doc::BlendMode;
use draftnook_doc::kurbo::{Affine, Rect};
use tiny_skia::{IntRect, Mask, Pixmap, PixmapPaint, PixmapRef, Transform};

use crate::visible;

/// How a picture is put on another one.
#[derive(Clone, Copy)]
pub struct Merge {
    pub opacity: f64,
    pub blend: BlendMode,
}

impl Merge {
    pub const ON_TOP: Self = Self {
        opacity: 1.0,
        blend: BlendMode::Normal,
    };
}

/// Draws into a new picture that covers `area`, as far as it is visible, and merges the
/// result with `pixmap`. The new picture has its own view.
pub fn draw_apart(
    pixmap: &mut Pixmap,
    area: Rect,
    merge: Merge,
    view: Affine,
    draw: impl FnOnce(&mut Pixmap, Affine),
) {
    let area = area.intersect(visible(pixmap)).expand();
    let offset = area.origin().to_vec2();
    let Some(mut layer) = Pixmap::new(area.width() as u32, area.height() as u32) else {
        return;
    };
    draw(&mut layer, Affine::translate(-offset) * view);
    let (x, y) = (offset.x as i32, offset.y as i32);
    let paint = PixmapPaint {
        opacity: merge.opacity as f32,
        blend_mode: match blend_mode(merge.blend) {
            Some(mode) => mode,
            None => return linear_burn(pixmap, layer.as_ref(), merge.opacity, (x, y)),
        },
        ..Default::default()
    };
    pixmap.draw_pixmap(x, y, layer.as_ref(), &paint, Transform::identity(), None);
}

/// Draws on a copy of the picture, and keeps only what the mask from `draw` shows. This
/// way, the content still sees the colors behind it, for example to be multiplied with them.
pub fn draw_cut(
    pixmap: &mut Pixmap,
    area: Rect,
    view: Affine,
    draw: impl FnOnce(&mut Pixmap, Affine) -> Option<Mask>,
) {
    let area = area.intersect(visible(pixmap)).expand();
    let offset = area.origin().to_vec2();
    let (x, y) = (offset.x as i32, offset.y as i32);
    let rect = IntRect::from_xywh(x, y, area.width() as u32, area.height() as u32);
    let Some(mut layer) = rect.and_then(|rect| pixmap.clone_rect(rect)) else {
        return;
    };
    let Some(mask) = draw(&mut layer, Affine::translate(-offset) * view) else {
        return;
    };
    let width = layer.width() as usize;
    let rows = rows(pixmap, (x, y), width);
    let layers = layer.data().chunks_exact(4 * width);
    for ((row, layer), mask) in rows.zip(layers).zip(mask.data().chunks_exact(width)) {
        let (row, _) = row.as_chunks_mut::<4>();
        let (layer, _) = layer.as_chunks::<4>();
        for ((to, from), mask) in row.iter_mut().zip(layer).zip(mask) {
            let mask = u16::from(*mask);
            for (to, from) in to.iter_mut().zip(from) {
                let sum = u16::from(*from) * mask + u16::from(*to) * (255 - mask);
                *to = ((sum + 127) / 255) as u8;
            }
        }
    }
}

/// The part of each row that a picture of this width covers. It must lie inside.
fn rows(pixmap: &mut Pixmap, (x, y): (i32, i32), width: usize) -> impl Iterator<Item = &mut [u8]> {
    let (left, length) = (4 * x as usize, 4 * pixmap.width() as usize);
    let rows = pixmap.data_mut().chunks_exact_mut(length).skip(y as usize);
    rows.map(move |row| &mut row[left..left + 4 * width])
}

/// `None` for the one that tiny-skia does not have.
fn blend_mode(mode: BlendMode) -> Option<tiny_skia::BlendMode> {
    Some(match mode {
        BlendMode::Normal => tiny_skia::BlendMode::SourceOver,
        BlendMode::Darken => tiny_skia::BlendMode::Darken,
        BlendMode::Multiply => tiny_skia::BlendMode::Multiply,
        BlendMode::LinearBurn => return None,
        BlendMode::ColorBurn => tiny_skia::BlendMode::ColorBurn,
        BlendMode::Lighten => tiny_skia::BlendMode::Lighten,
        BlendMode::Screen => tiny_skia::BlendMode::Screen,
        BlendMode::LinearDodge => tiny_skia::BlendMode::Plus,
        BlendMode::ColorDodge => tiny_skia::BlendMode::ColorDodge,
        BlendMode::Overlay => tiny_skia::BlendMode::Overlay,
        BlendMode::SoftLight => tiny_skia::BlendMode::SoftLight,
        BlendMode::HardLight => tiny_skia::BlendMode::HardLight,
        BlendMode::Difference => tiny_skia::BlendMode::Difference,
        BlendMode::Exclusion => tiny_skia::BlendMode::Exclusion,
        BlendMode::Hue => tiny_skia::BlendMode::Hue,
        BlendMode::Saturation => tiny_skia::BlendMode::Saturation,
        BlendMode::Color => tiny_skia::BlendMode::Color,
        BlendMode::Luminosity => tiny_skia::BlendMode::Luminosity,
    })
}

/// The sum of both colors minus white. Only where both pictures are something is blended,
/// and the rest of each stays as it is.
fn linear_burn(pixmap: &mut Pixmap, layer: PixmapRef, opacity: f64, place: (i32, i32)) {
    let width = layer.width() as usize;
    let layers = layer.data().chunks_exact(4 * width);
    for (row, layer) in rows(pixmap, place, width).zip(layers) {
        let (row, _) = row.as_chunks_mut::<4>();
        let (layer, _) = layer.as_chunks::<4>();
        for (to, from) in row.iter_mut().zip(layer) {
            let below = to.map(|value| f32::from(value) / 255.0);
            let above = from.map(|value| f32::from(value) / 255.0 * opacity as f32);
            let (alpha, alpha_below) = (above[3], below[3]);
            for (index, to) in to.iter_mut().enumerate() {
                let (above, below) = (above[index], below[index]);
                // All colors are already multiplied by their alpha.
                let both = match index {
                    3 => alpha * alpha_below,
                    _ => (above * alpha_below + below * alpha - alpha * alpha_below).max(0.0),
                };
                let sum = above * (1.0 - alpha_below) + below * (1.0 - alpha) + both;
                *to = (sum * 255.0).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Color;

    #[test]
    fn single_pixels_have_the_calculated_color() {
        let above = [0.8, 0.4, 0.2];
        let below = [0.5, 0.75, 1.0];
        for (blend, expected) in [
            (BlendMode::Normal, above),
            (BlendMode::Multiply, [0.4, 0.3, 0.2]),
            (BlendMode::Screen, [0.9, 0.85, 1.0]),
            (BlendMode::LinearBurn, [0.3, 0.15, 0.2]),
            (BlendMode::LinearDodge, [1.0; 3]),
            (BlendMode::Darken, [0.5, 0.4, 0.2]),
            (BlendMode::Lighten, [0.8, 0.75, 1.0]),
            (BlendMode::Difference, [0.3, 0.35, 0.8]),
        ] {
            for opacity in [1.0, 0.5] {
                // A sum of light: half as much light is added, before white is the limit.
                if blend == BlendMode::LinearDodge && opacity < 1.0 {
                    continue;
                }
                let color = |[r, g, b]: [f32; 3]| Color::from_rgba(r, g, b, 1.0).unwrap();
                let mut pixmap = Pixmap::new(1, 1).unwrap();
                pixmap.fill(color(below));
                let merge = Merge { opacity, blend };
                let area = Rect::new(0.0, 0.0, 1.0, 1.0);
                draw_apart(&mut pixmap, area, merge, Affine::IDENTITY, |layer, _| {
                    layer.fill(color(above));
                });
                for (channel, value) in pixmap.data()[..3].iter().enumerate() {
                    let opacity = opacity as f32;
                    let mixed = expected[channel] * opacity + below[channel] * (1.0 - opacity);
                    let difference = (f32::from(*value) - mixed * 255.0).abs();
                    assert!(difference < 2.5, "{blend:?} {opacity}: {value} {mixed}");
                }
            }
        }
    }
}
