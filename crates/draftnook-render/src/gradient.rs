use draftnook_doc::kurbo::{Affine, Size};
use draftnook_doc::{Gradient, GradientKind};
use tiny_skia::{
    GradientStop, LinearGradient, Paint, Point, RadialGradient, SpreadMode, Transform,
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
