//! The light in a piece of glass. This is an approximation: it looks right, but it does not
//! follow the paths of real light.

use draftnook_doc::Glass;
use draftnook_doc::kurbo::{Rect, Vec2};
use tiny_skia::{FillRule, Mask, Path, Pixmap, PremultipliedColorU8, Transform};

use crate::blur::blur;
use crate::grain::between;

/// How much of the brightest place is white.
const HIGHLIGHT: f64 = 0.7;
/// Some light leaves the glass on the other side.
const OPPOSITE: f64 = 0.4;

/// Bends the picture behind the glass at its edge and adds the light on it. `picture` lies at
/// `area`. `path` is the shape of the glass, and one unit of the layer is `scale` pixels.
pub fn bend(
    picture: &Pixmap,
    area: Rect,
    (path, rule): (&Path, FillRule),
    glass: &Glass,
    scale: f64,
) -> Option<Pixmap> {
    let depth = glass.depth * scale;
    let deviation = (depth / 2.0).max(0.5);
    // Blurry, the shape is like a hill: it is steep at the edge and flat in the middle. Its
    // slope says where the edge is, and how close.
    let margin = (3.0 * deviation).ceil() + 1.0;
    let hill = area.inflate(margin, margin);
    let mut mask = Mask::new(hill.width() as u32, hill.height() as u32)?;
    let to_hill = Transform::from_translate(-hill.x0 as f32, -hill.y0 as f32);
    mask.fill_path(path, rule, true, to_hill);
    let mut heights: Vec<f32> = mask
        .data()
        .iter()
        .map(|value| f32::from(*value) / 255.0)
        .collect();
    let columns = mask.width() as usize;
    blur(&mut heights, columns, deviation);
    // With this factor, the slope of a straight edge is 1.
    let steepest = deviation * std::f64::consts::TAU.sqrt();

    let light = Vec2::from_angle((glass.angle - 90.0).to_radians());
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let mut result = picture.clone();
    for (index, pixel) in result.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (index % width, index / width);
        let place = (y + margin as usize) * columns + x + margin as usize;
        let difference = |step: usize| f64::from(heights[place + step] - heights[place - step]);
        let inwards = Vec2::new(difference(1), difference(columns)) * steepest / 2.0;
        let slope = inwards.hypot();
        if slope < 0.01 {
            continue;
        }
        let moved = inwards * (depth * glass.strength / slope.max(1.0));
        let limit = |value: f64, size: usize| value.clamp(0.0, (size - 1) as f64);
        let from = (
            limit(x as f64 + moved.x, width),
            limit(y as f64 + moved.y, height),
        );
        let bent = between(picture.pixels(), (width, height), from.0, from.1);
        // Brightest where the edge faces the light.
        let facing = -inwards.dot(light) / slope;
        let side = if facing > 0.0 { 1.0 } else { OPPOSITE };
        let bright = HIGHLIGHT * glass.strength * side * facing.powi(2) * slope.min(1.0).powi(6);
        *pixel = brighter(bent, bright);
    }
    Some(result)
}

fn brighter(color: PremultipliedColorU8, share: f64) -> PremultipliedColorU8 {
    let alpha = color.alpha();
    let part = |value: u8| value + (f64::from(alpha - value) * share).round() as u8;
    let (red, green, blue) = (part(color.red()), part(color.green()), part(color.blue()));
    PremultipliedColorU8::from_rgba(red, green, blue, alpha).unwrap_or(color)
}
