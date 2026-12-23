use draftnook_doc::kurbo::{self, Affine, Rect, Size};
use draftnook_doc::{Color, Gradient, GradientKind};
use tiny_skia::{
    GradientStop, LinearGradient, Paint, Pixmap, Point, RadialGradient, SpreadMode, SweepGradient,
    Transform,
};

/// `to_pixels` leads from the layer to the picture.
pub fn paint(
    gradient: &Gradient,
    opacity: f64,
    layer: Size,
    to_pixels: Affine,
) -> Option<Paint<'static>> {
    let stops = gradient.stops.iter().filter_map(|stop| {
        let color = crate::color(stop.color, opacity)?;
        Some(GradientStop::new(stop.offset as f32, color))
    });
    let stops = Vec::from_iter(stops);
    let transform = to_pixels * gradient.to_layer(layer);
    let [a, b, c, d, e, f] = transform.as_coeffs().map(|value| value as f32);
    let transform = Transform::from_row(a, b, c, d, e, f);
    let (start, spread) = (Point::zero(), SpreadMode::Pad);
    let shader = match gradient.kind {
        GradientKind::Linear => {
            let end = Point::from_xy(1.0, 0.0);
            LinearGradient::new(start, end, stops, spread, transform)
        }
        GradientKind::Radial => {
            RadialGradient::new(start, 0.0, start, 1.0, stops, spread, transform)
        }
        GradientKind::Angular => SweepGradient::new(start, 0.0, 360.0, stops, spread, transform),
        // Has no shader, see `diamond`.
        GradientKind::Diamond => None,
    };
    let Some(shader) = shader else {
        // Without a length, everything lies behind its end.
        return crate::solid(gradient.stops.last()?.color, opacity);
    };
    Some(Paint {
        shader,
        ..Default::default()
    })
}

/// tiny-skia has no such gradient, so this calculates every pixel of an area, which is in
/// whole pixels of the picture.
pub fn diamond(gradient: &Gradient, layer: Size, to_pixels: Affine, area: Rect) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(area.width() as u32, area.height() as u32)?;
    let to_gradient = (to_pixels * gradient.to_layer(layer)).inverse();
    // Without an extent, everything lies behind its end.
    let is_flat = !to_gradient.is_finite();
    let colors = (0..=STEPS).map(|step| {
        let color = color_at(gradient, step as f64 / STEPS as f64);
        crate::color(color, 1.0).map(|color| color.premultiply().to_color_u8())
    });
    let colors = Vec::from_iter(colors);
    let width = pixmap.width() as usize;
    for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        let (x, y) = ((index % width) as f64, (index / width) as f64);
        let point = to_gradient * (area.origin() + kurbo::Vec2::new(x + 0.5, y + 0.5));
        let place = if is_flat {
            1.0
        } else {
            point.x.abs() + point.y.abs()
        };
        if let Some(color) = colors[(place.min(1.0) * STEPS as f64) as usize] {
            *pixel = color;
        }
    }
    Some(pixmap)
}

/// Enough that two neighbors look the same.
const STEPS: usize = 1024;

fn color_at(gradient: &Gradient, offset: f64) -> Color {
    let stops = &gradient.stops;
    let next = stops.partition_point(|stop| stop.offset <= offset);
    match (next.checked_sub(1).map(|last| stops[last]), stops.get(next)) {
        (Some(last), Some(next)) => {
            let share = ((offset - last.offset) / (next.offset - last.offset)) as f32;
            let mix = |from: f32, to: f32| from + (to - from) * share;
            Color {
                red: mix(last.color.red, next.color.red),
                green: mix(last.color.green, next.color.green),
                blue: mix(last.color.blue, next.color.blue),
                alpha: mix(last.color.alpha, next.color.alpha),
            }
        }
        (Some(only), None) => only.color,
        (None, Some(only)) => only.color,
        (None, None) => Color::hex(0),
    }
}
