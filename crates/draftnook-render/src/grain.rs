//! Noise on a layer, and edges like torn paper.
//!
//! The random numbers depend only on the place in the layer. Otherwise the picture would
//! flicker while it moves, and an export would look different.

use draftnook_doc::kurbo::{Affine, Point, Rect};
use draftnook_doc::{Noise, Texture};
use tiny_skia::{Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

use crate::{color, visible};

/// A number from 0 to 1 that always belongs to this cell of a grid.
fn random(x: i64, y: i64) -> f64 {
    // Two steps of SplitMix64: large odd factors spread every bit over the whole number.
    let mut bits = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).rotate_left(32);
    for factor in [0xBF58_476D_1CE4_E5B9, 0x94D0_49BB_1331_11EB] {
        bits = (bits ^ (bits >> 30)).wrapping_mul(factor);
    }
    ((bits ^ (bits >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
}

/// Softly goes from one random number to the next, from -1 to 1.
fn wave(point: Point) -> f64 {
    let (left, top) = (point.x.floor(), point.y.floor());
    let soft = |share: f64| share * share * (3.0 - 2.0 * share);
    let (x, y) = (soft(point.x - left), soft(point.y - top));
    let at = |right: i64, down: i64| {
        random(
            (left as i64).wrapping_add(right),
            (top as i64).wrapping_add(down),
        )
    };
    let upper = at(0, 0) * (1.0 - x) + at(1, 0) * x;
    let lower = at(0, 1) * (1.0 - x) + at(1, 1) * x;
    2.0 * (upper * (1.0 - y) + lower * y) - 1.0
}

/// Fills the picture with dots. `to_pixels` leads from the layer into the picture.
pub fn noise(picture: &mut Pixmap, noise: &Noise, to_pixels: Affine) {
    let Some(color) = color(noise.color, 1.0) else {
        return;
    };
    let color = color.premultiply().to_color_u8();
    // Dots that are smaller than a pixel would flicker while zooming.
    let pixels = noise.size * to_pixels.determinant().abs().sqrt();
    let size = noise.size * (-pixels.log2()).ceil().max(0.0).exp2();
    let to_cells = Affine::scale(1.0 / size) * to_pixels.inverse();
    let width = picture.width() as usize;
    for (index, pixel) in picture.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (index % width, index / width);
        let cell = to_cells * Point::new(x as f64 + 0.5, y as f64 + 0.5);
        if random(cell.x.floor() as i64, cell.y.floor() as i64) < noise.density {
            *pixel = color;
        }
    }
}

/// Moves every pixel of what `draw` paints by a random distance. Inside of an even color,
/// nobody sees that, but the edges become rough.
pub fn draw_rough(
    pixmap: &mut Pixmap,
    extent: Rect,
    texture: &Texture,
    (view, layer): (Affine, Affine),
    draw: impl FnOnce(&mut Pixmap, Affine),
) {
    let to_pixels = view * layer;
    let depth = texture.depth * to_pixels.determinant().abs().sqrt();
    // Pixels beside the visible part can move into it.
    let area = extent.intersect(visible(pixmap).inflate(depth, depth));
    let area = area.expand();
    let (width, height) = (area.width() as usize, area.height() as usize);
    let source = Pixmap::new(width as u32, height as u32);
    let (Some(mut source), Some(mut result)) = (source.clone(), source) else {
        return;
    };
    draw(
        &mut source,
        Affine::translate(-area.origin().to_vec2()) * view,
    );
    let to_waves = Affine::scale(1.0 / texture.size)
        * to_pixels.inverse()
        * Affine::translate(area.origin().to_vec2());
    let pixels = source.pixels();
    for (index, pixel) in result.pixels_mut().iter_mut().enumerate() {
        let (x, y) = ((index % width) as f64 + 0.5, (index / width) as f64 + 0.5);
        let place = to_waves * Point::new(x, y);
        // The second one is far away, so both directions are independent.
        let right = wave(place) * depth;
        let down = wave(place + (1000.5, 1000.5)) * depth;
        *pixel = between(pixels, (width, height), x + right - 0.5, y + down - 0.5);
    }
    let paint = PixmapPaint::default();
    let (x, y) = (area.x0 as i32, area.y0 as i32);
    pixmap.draw_pixmap(x, y, result.as_ref(), &paint, Transform::identity(), None);
}

/// The color at a place that can lie between four pixels.
pub fn between(
    pixels: &[PremultipliedColorU8],
    (width, height): (usize, usize),
    x: f64,
    y: f64,
) -> PremultipliedColorU8 {
    let (left, top) = (x.floor(), y.floor());
    let (right_share, lower_share) = (x - left, y - top);
    let mut sums = [0.0; 4];
    for (column, row, share) in [
        (0.0, 0.0, (1.0 - right_share) * (1.0 - lower_share)),
        (1.0, 0.0, right_share * (1.0 - lower_share)),
        (0.0, 1.0, (1.0 - right_share) * lower_share),
        (1.0, 1.0, right_share * lower_share),
    ] {
        let (x, y) = (left + column, top + row);
        if x < 0.0 || y < 0.0 || x >= width as f64 || y >= height as f64 {
            continue;
        }
        let pixel = pixels[y as usize * width + x as usize];
        let channels = [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()];
        for (sum, channel) in sums.iter_mut().zip(channels) {
            *sum += f64::from(channel) * share;
        }
    }
    let [red, green, blue, alpha] = sums.map(|sum| sum.round() as u8);
    PremultipliedColorU8::from_rgba(red, green, blue, alpha)
        .unwrap_or(PremultipliedColorU8::TRANSPARENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::Color;

    fn dots(density: f64, to_pixels: Affine) -> Pixmap {
        let mut picture = Pixmap::new(100, 100).unwrap();
        let settings = Noise {
            size: 1.0,
            density,
            color: Color::hex(0),
        };
        noise(&mut picture, &settings, to_pixels);
        picture
    }

    #[test]
    fn noise_is_always_the_same() {
        assert_eq!(
            dots(0.5, Affine::IDENTITY).data(),
            dots(0.5, Affine::IDENTITY).data()
        );
        // It moves together with the layer.
        let (still, moved) = (
            dots(0.5, Affine::IDENTITY),
            dots(0.5, Affine::translate((7.0, 3.0))),
        );
        for y in 0..90 {
            for x in 0..90 {
                assert_eq!(still.pixel(x, y), moved.pixel(x + 7, y + 3));
            }
        }
    }

    #[test]
    fn the_density_is_the_share_of_the_dots() {
        for (density, scale) in [(0.0, 1.0), (0.2, 1.0), (0.2, 0.1), (0.7, 3.0), (1.0, 1.0)] {
            let picture = dots(density, Affine::scale(scale));
            let count = picture.pixels().iter().filter(|pixel| pixel.alpha() > 0);
            let share = count.count() as f64 / 10_000.0;
            assert!((share - density).abs() < 0.05, "{density}: {share}");
        }
    }

    #[test]
    fn waves_are_soft_and_have_no_direction() {
        let mut sum = 0.0;
        for step in 0..10_000 {
            let point = Point::new(f64::from(step % 100) * 0.37, f64::from(step / 100) * 0.41);
            let value = wave(point);
            assert!((-1.0..=1.0).contains(&value));
            assert!((value - wave(point + (0.01, 0.0))).abs() < 0.04);
            sum += value;
        }
        assert!((sum / 10_000.0).abs() < 0.05, "{sum}");
    }
}
