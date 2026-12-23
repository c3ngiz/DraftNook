//! Colors for the picker: conversion between ways to describe them.

/// Red, green, blue and alpha, from 0 to 1.
pub type Rgba = [f32; 4];

/// Hue in degrees, saturation and brightness from 0 to 1. This is how the picker shows
/// colors: the area has saturation and brightness, the slider has the hue.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Hsb {
    pub hue: f32,
    pub saturation: f32,
    pub brightness: f32,
}

impl Hsb {
    pub fn from_rgb([red, green, blue]: [f32; 3]) -> Self {
        let max = red.max(green).max(blue);
        let range = max - red.min(green).min(blue);
        let hue = if range == 0.0 {
            0.0
        } else if max == red {
            60.0 * ((green - blue) / range).rem_euclid(6.0)
        } else if max == green {
            60.0 * ((blue - red) / range + 2.0)
        } else {
            60.0 * ((red - green) / range + 4.0)
        };
        Self {
            hue,
            saturation: if max == 0.0 { 0.0 } else { range / max },
            brightness: max,
        }
    }

    pub fn to_rgb(self) -> [f32; 3] {
        // Each part is highest around its own hue: red at 0, green at 120, blue at 240.
        [5.0, 3.0, 1.0].map(|offset: f32| {
            let k = (offset + self.hue / 60.0).rem_euclid(6.0);
            let part = k.min(4.0 - k).clamp(0.0, 1.0);
            self.brightness * (1.0 - self.saturation * part)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_lead_back_to_the_same_color() {
        for red in 0..=8 {
            for green in 0..=8 {
                for blue in 0..=8 {
                    let rgb = [red, green, blue].map(|part| part as f32 / 8.0);
                    let hsb = Hsb::from_rgb(rgb);
                    let back = hsb.to_rgb();
                    let same = back.iter().zip(rgb).all(|(a, b)| (a - b).abs() < 1e-4);
                    assert!(same, "{rgb:?} became {back:?}");
                }
            }
        }
    }

    #[test]
    fn known_colors() {
        let orange = Hsb::from_rgb([1.0, 0.5, 0.0]);
        assert_eq!(
            (orange.hue, orange.saturation, orange.brightness),
            (30.0, 1.0, 1.0)
        );
    }
}
