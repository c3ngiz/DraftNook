//! Typing a color as HEX, RGB, HSL or HSB.

use egui::{Id, Ui};

use crate::color::{Hsb, Rgba, parse_hex, to_hex};
use crate::tokens::Theme;
use crate::{FieldResult, number_field, segmented_control, text_field};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Format {
    #[default]
    Hex,
    Rgb,
    Hsl,
    Hsb,
}

const FORMATS: [(Format, &str); 4] = [
    (Format::Hex, "HEX"),
    (Format::Rgb, "RGB"),
    (Format::Hsl, "HSL"),
    (Format::Hsb, "HSB"),
];

/// Returns `true` when a change is complete and `false` while a label is dragged.
pub(crate) fn color_fields(
    ui: &mut Ui,
    theme: &Theme,
    color: &mut Hsb,
    alpha: &mut f32,
) -> Option<bool> {
    // The same for every picker, and only until the app is closed.
    let id = Id::unique("color format");
    let mut format: Option<Format> = Some(ui.data(|data| data.get_temp(id).unwrap_or_default()));
    segmented_control(ui, theme, &mut format, &FORMATS);
    let format = format.unwrap_or_default();
    ui.data_mut(|data| data.insert_temp(id, format));
    let fields = match format {
        Format::Hex => hex_field(ui, theme, color, alpha),
        Format::Rgb => {
            let mut rgb = color.to_rgb();
            let ranges = [("R", 255.0), ("G", 255.0), ("B", 255.0)];
            let done = parts(ui, theme, &mut rgb, ranges);
            if done.is_some() {
                *color = Hsb::from_rgb(rgb);
            }
            done
        }
        Format::Hsl => {
            let [hue, saturation, lightness] = color.to_hsl();
            let mut hsl = [hue / 360.0, saturation, lightness];
            let done = parts(
                ui,
                theme,
                &mut hsl,
                [("H", 360.0), ("S", 100.0), ("L", 100.0)],
            );
            if done.is_some() {
                *color = Hsb::from_hsl([hsl[0] * 360.0, hsl[1], hsl[2]]);
            }
            done
        }
        Format::Hsb => {
            let mut hsb = [color.hue / 360.0, color.saturation, color.brightness];
            let done = parts(
                ui,
                theme,
                &mut hsb,
                [("H", 360.0), ("S", 100.0), ("B", 100.0)],
            );
            if done.is_some() {
                *color = Hsb {
                    hue: hsb[0] * 360.0,
                    saturation: hsb[1],
                    brightness: hsb[2],
                };
            }
            done
        }
    };
    let opacity = part(ui, theme, "Opacity", alpha, 100.0, "%");
    fields.or(opacity)
}

fn hex_field(ui: &mut Ui, theme: &Theme, color: &mut Hsb, alpha: &mut f32) -> Option<bool> {
    let [red, green, blue] = color.to_rgb();
    let old: Rgba = [red, green, blue, *alpha];
    let mut text = to_hex(old);
    if text_field(ui, theme, "HEX", &mut text, None) != FieldResult::Committed {
        return None;
    }
    // A text that is not a color brings the old one back.
    let [red, green, blue, new_alpha] = parse_hex(&text, old)?;
    *color = Hsb::from_rgb([red, green, blue]);
    *alpha = new_alpha;
    Some(true)
}

/// Three number fields next to each other. The values go from 0 to 1.
fn parts(
    ui: &mut Ui,
    theme: &Theme,
    values: &mut [f32; 3],
    fields: [(&str, f64); 3],
) -> Option<bool> {
    let mut done = None;
    ui.columns_const(|columns: &mut [Ui; 3]| {
        for ((ui, value), (label, max)) in columns.iter_mut().zip(values).zip(fields) {
            done = part(ui, theme, label, value, max, "").or(done);
        }
    });
    done
}

/// `max` is what 1 is shown as.
fn part(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    value: &mut f32,
    max: f64,
    unit: &str,
) -> Option<bool> {
    let shown = (f64::from(*value) * max).round();
    let edit = number_field(ui, theme, label, Some(shown), unit)?;
    *value = (edit.change.apply(shown, &(0.0..=max)) / max) as f32;
    Some(edit.done)
}
