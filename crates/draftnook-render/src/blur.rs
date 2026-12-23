//! Blurs masks and pictures. A real Gaussian blur would look at every pixel within its reach. Three
//! box blurs one after the other look the same, and take the same time for every size.

use draftnook_doc::kurbo::{Affine, Line, Point, Rect};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use crate::visible;

/// From here on, a blur is calculated with fewer pixels. Nobody can see that, because
/// nothing in the result is smaller than the deviation.
const MAX_DEVIATION: f64 = 8.0;

/// How many pixels on each side become one.
pub fn step(deviation: f64) -> f64 {
    (deviation / MAX_DEVIATION).log2().ceil().max(0.0).exp2()
}

/// Draws something blurry into `pixmap`. `extent` is what it can cover, together with its
/// soft edge, and `deviation` is in pixels.
pub fn draw_blurred(
    pixmap: &mut Pixmap,
    extent: Rect,
    (deviation, line): (f64, Option<Line>),
    view: Affine,
    draw: impl FnOnce(&mut Pixmap, Affine),
) {
    // Where it stays sharp, all pixels are needed.
    let step = if line.is_some() { 1.0 } else { step(deviation) };
    // What is not visible itself can still shine into the picture.
    let reach = reach(deviation);
    let area = extent
        .intersect(visible(pixmap).inflate(reach, reach))
        .expand();
    let [width, height] = [area.width(), area.height()].map(|side| (side / step).ceil() as u32);
    let Some(mut picture) = Pixmap::new(width, height) else {
        return;
    };
    let to_area = Affine::scale(1.0 / step) * Affine::translate(-area.origin().to_vec2());
    draw(&mut picture, to_area * view);
    let result = if line.is_some() {
        let offset = Affine::translate(-area.origin().to_vec2());
        let line = line.map(|line| offset * line);
        let all = visible(&picture);
        blurred_part(&picture, all, deviation, line, Outside::Empty)
    } else {
        blur_picture(&mut picture, deviation / step, Outside::Empty);
        enlarged(picture, step)
    };
    if let Some(picture) = result {
        let (x, y) = (area.x0 as i32, area.y0 as i32);
        let (paint, transform) = (PixmapPaint::default(), Transform::identity());
        pixmap.draw_pixmap(x, y, picture.as_ref(), &paint, transform, None);
    }
}

/// What lies beside a picture.
#[derive(Clone, Copy, PartialEq)]
pub enum Outside {
    Empty,
    /// More of the same, but it is not known.
    Unknown,
}

fn blur_picture(picture: &mut Pixmap, deviation: f64, outside: Outside) {
    let width = picture.width() as usize;
    // How much of the result comes from inside of the picture.
    let mut known = vec![1.0; picture.pixels().len()];
    if outside == Outside::Unknown {
        blur(&mut known, width, deviation);
    }
    // The colors are multiplied by their alpha. So a transparent pixel, which is black in
    // memory, does not make its neighbors darker.
    for channel in 0..4 {
        let values = picture.data().iter().skip(channel).step_by(4);
        let mut values: Vec<f32> = values.map(|value| f32::from(*value)).collect();
        blur(&mut values, width, deviation);
        let pixels = picture.data_mut().iter_mut().skip(channel).step_by(4);
        for ((to, from), known) in pixels.zip(values).zip(&known) {
            *to = (from / known).round() as u8;
        }
    }
}

/// Where a blur starts and where it is complete, in pixels. Between them, it is mixed from
/// pictures that are blurred by these parts of the full deviation.
const LEVELS: [f64; 3] = [0.25, 0.5, 1.0];

/// This part of the picture, blurry. With a line, the blur becomes stronger along it.
pub fn blurred_part(
    pixmap: &Pixmap,
    area: Rect,
    deviation: f64,
    line: Option<Line>,
    outside: Outside,
) -> Option<Pixmap> {
    let at = |part: f64| {
        let deviation = deviation * part;
        averaged(pixmap, area, deviation, step(deviation), outside)
    };
    let Some(line) = line else {
        return at(1.0);
    };
    let levels: Vec<_> = LEVELS.into_iter().map(at).collect::<Option<_>>()?;
    let mut result = averaged(pixmap, area, 0.0, 1.0, outside)?;
    let along = line.p1 - line.p0;
    let width = result.width() as usize;
    for (index, to) in result
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (index % width, index / width);
        let point = Point::new(x as f64 + 0.5, y as f64 + 0.5) + area.origin().to_vec2();
        let progress = (point - line.p0).dot(along) / along.hypot2();
        // Without a length, there is only a start.
        let part = if progress > 0.0 {
            progress.min(1.0)
        } else {
            continue;
        };
        let next = LEVELS
            .iter()
            .position(|level| part <= *level)
            .unwrap_or(LEVELS.len() - 1);
        let start = if next == 0 { 0.0 } else { LEVELS[next - 1] };
        let share = ((part - start) / (LEVELS[next] - start)) as f32;
        let pixel = |level: &Pixmap| {
            let index = 4 * (y * level.width() as usize + x);
            [0, 1, 2, 3].map(|channel| level.data()[index + channel])
        };
        let before = if next == 0 {
            *to
        } else {
            pixel(&levels[next - 1])
        };
        let after = pixel(&levels[next]);
        for (channel, to) in to.iter_mut().enumerate() {
            let [before, after] = [before[channel], after[channel]].map(f32::from);
            *to = (before + (after - before) * share).round() as u8;
        }
    }
    Some(result)
}

/// How far a blur reaches, together with the pixels that are put together.
pub fn reach(deviation: f64) -> f64 {
    3.0 * deviation + 2.0 * step(deviation)
}

/// `step` pixels in both directions become one before the blur.
fn averaged(
    pixmap: &Pixmap,
    area: Rect,
    deviation: f64,
    step: f64,
    outside: Outside,
) -> Option<Pixmap> {
    let (left, top) = (area.x0 as usize, area.y0 as usize);
    let (right, bottom) = (area.x1 as usize, area.y1 as usize);
    let side = step as usize;
    let small = |length: usize| length.div_ceil(side) as u32;
    let mut picture = Pixmap::new(small(right - left), small(bottom - top))?;
    let columns = picture.width() as usize;
    let pixels = pixmap.pixels();
    for (index, to) in picture
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (left + index % columns * side, top + index / columns * side);
        let mut sums = [0; 4];
        let mut count = 0;
        for y in y..(y + side).min(bottom) {
            let row = y * pixmap.width() as usize;
            for pixel in &pixels[row + x..row + (x + side).min(right)] {
                let channels = [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()];
                for (sum, channel) in sums.iter_mut().zip(channels) {
                    *sum += u32::from(channel);
                }
                count += 1;
            }
        }
        for (to, sum) in to.iter_mut().zip(sums) {
            *to = ((sum + count / 2) / count) as u8;
        }
    }
    blur_picture(&mut picture, deviation / step, outside);
    enlarged(picture, step)
}

/// Every pixel becomes `step` pixels wide and high, with soft steps between them.
pub fn enlarged(picture: Pixmap, step: f64) -> Option<Pixmap> {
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

/// `pixels` are rows of this width. What lies outside counts as 0.
pub fn blur(pixels: &mut Vec<f32>, width: usize, deviation: f64) {
    let height = pixels.len().checked_div(width).unwrap_or(0);
    if height == 0 || deviation <= 0.0 {
        return;
    }
    let kernel = Kernel::new(deviation / f64::sqrt(3.0));
    let mut other = vec![0.0; pixels.len()];
    // Turning the picture twice is faster than walking through its columns, because
    // the processor loads memory in rows.
    for (from, to) in [(width, height), (height, width)] {
        for row in pixels.chunks_mut(from) {
            let buffer = &mut other[..from];
            for _ in 0..3 {
                kernel.apply(row, buffer);
                row.copy_from_slice(buffer);
            }
        }
        for (y, row) in pixels.chunks(from).enumerate() {
            for (x, value) in row.iter().enumerate() {
                other[x * to + y] = *value;
            }
        }
        std::mem::swap(pixels, &mut other);
    }
}

/// The average of the pixels around one. The two at the ends only count in part, so that
/// a slightly larger blur also looks slightly larger.
struct Kernel {
    /// Full pixels on each side.
    radius: usize,
    /// How much the next pixel counts, from 0 to 1.
    edge: f32,
    total: f32,
}

impl Kernel {
    /// Chosen in a way that the deviation of this kernel is exactly the wanted one.
    fn new(deviation: f64) -> Self {
        let variance = deviation * deviation;
        let radius = (((12.0 * variance + 1.0).sqrt() - 1.0) / 2.0).floor();
        let width = 2.0 * radius + 1.0;
        let next = radius + 1.0;
        let missing = width * (variance - radius * next / 3.0);
        let edge = missing / (2.0 * (next * next - variance));
        Self {
            radius: radius as usize,
            edge: edge as f32,
            total: (width + 2.0 * edge) as f32,
        }
    }

    fn apply(&self, from: &[f32], to: &mut [f32]) {
        let at = |index: Option<usize>| index.and_then(|index| from.get(index)).unwrap_or(&0.0);
        // The sum of the full pixels around the current one. One comes in on the right,
        // and one goes out on the left.
        let mut sum: f32 = from.iter().take(self.radius).sum();
        for (x, value) in to.iter_mut().enumerate() {
            let next = *at(Some(x + self.radius));
            sum += next;
            let left = *at(x.checked_sub(self.radius + 1));
            let right = *at(Some(x + self.radius + 1));
            *value = (sum + self.edge * (left + right)) / self.total;
            sum -= *at(x.checked_sub(self.radius));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slow way, to compare with.
    fn gauss(pixels: &[f32], deviation: f64) -> Vec<f32> {
        let weight = |distance: f64| (-distance * distance / (2.0 * deviation * deviation)).exp();
        let total: f64 = (-200..=200).map(|x| weight(f64::from(x))).sum();
        let value = |x: usize| {
            let all = pixels.iter().enumerate();
            let sum = all.map(|(i, value)| f64::from(*value) * weight(i as f64 - x as f64));
            (sum.sum::<f64>() / total) as f32
        };
        (0..pixels.len()).map(value).collect()
    }

    #[test]
    fn transparent_edges_stay_as_bright_as_the_rest() {
        let mut pixmap = Pixmap::new(80, 80).unwrap();
        let extent = Rect::new(0.0, 0.0, 80.0, 80.0);
        let view = Affine::IDENTITY;
        // The second one is calculated with fewer pixels.
        for deviation in [3.0, 9.0] {
            pixmap.fill(tiny_skia::Color::TRANSPARENT);
            draw_blurred(
                &mut pixmap,
                extent,
                (deviation, None),
                view,
                |picture, view| {
                    let side = |x: f64| (view * draftnook_doc::kurbo::Point::new(x, x)).x as f32;
                    let (start, end) = (side(30.0), side(50.0));
                    let rect = tiny_skia::Rect::from_ltrb(start, start, end, end).unwrap();
                    let mut paint = tiny_skia::Paint::default();
                    paint.set_color_rgba8(255, 255, 255, 255);
                    picture.fill_rect(rect, &paint, Transform::identity(), None);
                },
            );
            let pixels = pixmap.pixels();
            assert!(
                pixels
                    .iter()
                    .any(|pixel| (10..200).contains(&pixel.alpha()))
            );
            for pixel in pixels {
                assert_eq!([pixel.red(), pixel.green()], [pixel.alpha(); 2]);
            }
            let sum: f64 = pixels.iter().map(|pixel| f64::from(pixel.alpha())).sum();
            let expected = 20.0 * 20.0 * 255.0;
            assert!((sum / expected - 1.0).abs() < 0.03, "{deviation}: {sum}");
        }
    }

    #[test]
    fn fewer_pixels_look_the_same() {
        // A quarter in another color, which touches two edges of the picture.
        let mut pixmap = Pixmap::new(120, 90).unwrap();
        pixmap.fill(tiny_skia::Color::from_rgba8(250, 200, 0, 255));
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(20, 0, 160, 255);
        let rect = tiny_skia::Rect::from_ltrb(0.0, 0.0, 61.0, 47.0).unwrap();
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
        let area = Rect::new(0.0, 0.0, 120.0, 90.0);
        let blurred = |step| averaged(&pixmap, area, 9.0, step, Outside::Unknown).unwrap();
        let (exact, fast) = (blurred(1.0), blurred(2.0));
        assert_eq!((fast.width(), fast.height()), (120, 90));
        let pairs = exact.data().iter().zip(fast.data());
        let difference = pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(difference <= 5, "{difference}");
        // The edges do not fade out.
        assert!(exact.pixels().iter().all(|pixel| pixel.alpha() == 255));
        assert_eq!(exact.pixel(0, 0).unwrap().red(), 20);

        // From left to right, it becomes stronger.
        let line = Line::new((40.0, 0.0), (80.0, 0.0));
        let mixed = blurred_part(&pixmap, area, 9.0, Some(line), Outside::Unknown).unwrap();
        for y in 0..90 {
            for x in 0..40 {
                assert_eq!(mixed.pixel(x, y), pixmap.pixel(x, y));
            }
            for x in 80..120 {
                assert_eq!(mixed.pixel(x, y), fast.pixel(x, y));
            }
        }
        let same = |x| mixed.pixel(x, 47) == pixmap.pixel(x, 47);
        assert!(!same(60));
    }

    #[test]
    fn looks_like_a_gaussian_blur() {
        let edge: Vec<f32> = (0..200)
            .map(|x| if (70..130).contains(&x) { 255.0 } else { 0.0 })
            .collect();
        for deviation in [0.3, 0.5, 1.0, 1.7, 4.0, 10.0, 16.0] {
            let expected = gauss(&edge, deviation);
            // Once as a row and once as a column. Blurring across it changes nothing
            // but the brightness, because the rest is empty.
            let mut row = edge.clone();
            row.resize(200 * 200, 0.0);
            for y in 1..200 {
                row.copy_within(0..200, y * 200);
            }
            blur(&mut row, 200, deviation);
            let middle = &row[100 * 200..101 * 200];
            let difference = middle.iter().zip(&expected).map(|(a, b)| (a - b).abs());
            let worst = difference.fold(0.0, f32::max);
            assert!(worst < 255.0 * 0.04, "{deviation}: {worst}");
        }
    }

    #[test]
    fn keeps_the_brightness_and_the_direction() {
        // Higher than wide, with a single bright pixel that is not in the middle.
        let mut pixels = vec![0.0; 30 * 50];
        pixels[20 * 30 + 12] = 255.0;
        blur(&mut pixels, 30, 2.0);
        assert!((pixels.iter().sum::<f32>() - 255.0).abs() < 0.1);
        let brightest = (0..pixels.len()).max_by(|a, b| pixels[*a].total_cmp(&pixels[*b]));
        assert_eq!(brightest, Some(20 * 30 + 12));
        blur(&mut Vec::new(), 0, 2.0);
    }
}
