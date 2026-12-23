//! Blurs a mask. A real Gaussian blur would look at every pixel within its reach. Three
//! box blurs one after the other look the same, and take the same time for every size.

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
