//! Colors for the picker: conversion between ways to describe them, and hex text.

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

    /// Hue, saturation and lightness.
    pub fn to_hsl(self) -> [f32; 3] {
        let lightness = self.brightness * (1.0 - self.saturation / 2.0);
        let range = lightness.min(1.0 - lightness);
        let saturation = if range <= 0.0 {
            0.0
        } else {
            (self.brightness - lightness) / range
        };
        [self.hue, saturation, lightness]
    }

    pub fn from_hsl([hue, saturation, lightness]: [f32; 3]) -> Self {
        let brightness = lightness + saturation * lightness.min(1.0 - lightness);
        let saturation = if brightness == 0.0 {
            0.0
        } else {
            2.0 * (1.0 - lightness / brightness)
        };
        Self {
            hue,
            saturation,
            brightness,
        }
    }
}

/// Without transparency: `F2A33A`.
pub fn to_hex([red, green, blue, _]: Rgba) -> String {
    let byte = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("{:02X}{:02X}{:02X}", byte(red), byte(green), byte(blue))
}

/// Reads 3, 4, 6 or 8 digits with or without `#`. Without an alpha part, the color keeps
/// the one of `old`.
pub fn parse_hex(text: &str, old: Rgba) -> Option<Rgba> {
    let text = text.trim();
    let text = text.strip_prefix('#').unwrap_or(text);
    let digits: Option<Vec<u32>> = text.chars().map(|digit| digit.to_digit(16)).collect();
    let digits = digits?;
    let parts: Vec<u32> = match digits.len() {
        // Short for the same digit twice.
        3 | 4 => digits.iter().map(|digit| digit * 17).collect(),
        6 | 8 => digits
            .chunks(2)
            .map(|pair| pair[0] * 16 + pair[1])
            .collect(),
        _ => return None,
    };
    let mut color = old;
    for (target, part) in color.iter_mut().zip(parts) {
        *target = part as f32 / 255.0;
    }
    Some(color)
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
                    let hsl = Hsb::from_hsl(hsb.to_hsl());
                    for back in [hsb.to_rgb(), hsl.to_rgb()] {
                        let same = back.iter().zip(rgb).all(|(a, b)| (a - b).abs() < 1e-4);
                        assert!(same, "{rgb:?} became {back:?}");
                    }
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
        assert_eq!(orange.to_hsl(), [30.0, 1.0, 0.5]);
    }

    #[test]
    fn hex_has_four_lengths() {
        let old = [0.0, 0.0, 0.0, 0.25];
        assert_eq!(
            parse_hex("#F80", old),
            Some([1.0, 136.0 / 255.0, 0.0, 0.25])
        );
        assert_eq!(parse_hex("f80f", old), Some([1.0, 136.0 / 255.0, 0.0, 1.0]));
        assert_eq!(parse_hex(" FF8800 ", old), parse_hex("#F80", old));
        assert_eq!(parse_hex("#FF880000", old).map(|color| color[3]), Some(0.0));
        for text in ["", "#", "FF", "FF880", "GG8800", "ÄÖÜ"] {
            assert_eq!(parse_hex(text, old), None, "{text}");
        }
        assert_eq!(to_hex([1.0, 136.0 / 255.0, 0.0, 0.5]), "FF8800");
    }
}
