//! Fills with one color or a gradient, as agents read and write them. The angle is that of
//! CSS, but a document stores two points.

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{Document, Fill, Gradient, GradientKind, GradientStop, Paint};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use super::{color_name, color_text, read_color, short};

/// `#RRGGBB`, `#RRGGBBAA`, the ID of a color variable such as `v3`, `none`, or a gradient.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "fill: expected a color such as \"#7C3AED\", or a gradient such as \
        {\"gradient\": \"linear\", \"angle\": 90, \"stops\": [{\"at\": 0, \"color\": \"#7C3AED\"}]}"
)]
#[schemars(crate = "schemars")]
pub(crate) enum FillProps {
    Color(String),
    Gradient(GradientProps),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct GradientProps {
    gradient: GradientMode,
    /// Only for linear ones, in degrees like in CSS: 90 runs to the right, and 180, which is
    /// the default, down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    angle: Option<f64>,
    stops: Vec<StopProps>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum GradientMode {
    Linear,
    /// From the center to the edges, like the last two.
    Radial,
    Angular,
    Diamond,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
struct StopProps {
    /// From 0 to 1.
    at: f64,
    color: String,
}

const DOWN: f64 = 180.0;

impl FillProps {
    /// `None` for everything that these properties cannot say.
    pub(super) fn of(fill: &Fill, size: Size) -> Option<Self> {
        let Paint::Gradient(gradient) = &fill.paint else {
            return color_text(fill).map(Self::Color);
        };
        if !fill.visible || fill.opacity < 1.0 {
            return None;
        }
        let is_usual = || Gradient::new(gradient.kind, vec![]).transform == gradient.transform;
        let (mode, angle) = match gradient.kind {
            GradientKind::Linear => (GradientMode::Linear, Some(angle(gradient, size)?)),
            _ if !is_usual() => return None,
            GradientKind::Radial => (GradientMode::Radial, None),
            GradientKind::Angular => (GradientMode::Angular, None),
            GradientKind::Diamond => (GradientMode::Diamond, None),
        };
        let stops = gradient.stops.iter().map(|stop| StopProps {
            at: short(stop.offset),
            color: color_name(stop.color),
        });
        Some(Self::Gradient(GradientProps {
            gradient: mode,
            angle,
            stops: stops.collect(),
        }))
    }

    pub(super) fn read(&self, document: &Document, size: Size) -> Result<Option<Fill>, String> {
        let props = match self {
            Self::Color(color) => return Ok(read_color(document, "fill", color)?.map(Fill::solid)),
            Self::Gradient(props) => props,
        };
        let kind = match props.gradient {
            GradientMode::Linear => GradientKind::Linear,
            GradientMode::Radial => GradientKind::Radial,
            GradientMode::Angular => GradientKind::Angular,
            GradientMode::Diamond => GradientKind::Diamond,
        };
        let stops = props.stops.iter().map(|stop| {
            let color = read_color(document, "fill", &stop.color)?;
            Ok::<_, String>(GradientStop {
                offset: stop.at,
                color: color.ok_or("fill: a stop needs a color. #00000000 is transparent.")?,
            })
        });
        let mut stops = stops.collect::<Result<Vec<_>, _>>()?;
        stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        let mut gradient = Gradient::new(kind, stops);
        match (kind, props.angle) {
            (GradientKind::Linear, angle) => {
                gradient.transform = along(angle.unwrap_or(DOWN), size);
            }
            (_, Some(_)) => return Err("fill: only linear gradients have an angle".to_owned()),
            (_, None) => {}
        }
        Ok(Some(Fill {
            paint: Paint::Gradient(gradient),
            ..Fill::solid(draftnook_doc::Color::hex(0))
        }))
    }
}

/// Keeps the angle of a gradient whose layer gets another size. Without this, it would
/// become flatter or steeper together with the layer.
pub(crate) fn keep_angle(fill: &mut Fill, old: Size, new: Size) {
    if let Paint::Gradient(gradient) = &mut fill.paint
        && gradient.kind == GradientKind::Linear
        && let Some(angle) = angle(gradient, old)
    {
        gradient.transform = along(angle, new);
    }
}

/// Like in CSS, a gradient begins and ends where a line across it touches the corners.
fn along(angle: f64, size: Size) -> Affine {
    let size = drawn(size);
    let (x, y) = angle.to_radians().sin_cos();
    let direction = Vec2::new(x, -y);
    let length = (size.width * direction.x).abs() + (size.height * direction.y).abs();
    let line = direction * length;
    let start = Rect::from_origin_size(Point::ZERO, size).center() - line / 2.0;
    let to_layer = Affine::new([line.x, line.y, -line.y, line.x, start.x, start.y]);
    Gradient::from_layer(to_layer, size)
}

/// The angle for `along`, or `None` if someone has moved the ends by hand.
fn angle(gradient: &Gradient, size: Size) -> Option<f64> {
    let size = drawn(size);
    let to_gradient = gradient.to_layer(size).inverse();
    let [a, _, c, ..] = to_gradient.as_coeffs();
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let places =
        corners.map(|(x, y)| (to_gradient * Point::new(x * size.width, y * size.height)).x);
    let first = places.into_iter().fold(f64::INFINITY, f64::min);
    let last = places.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let fits = first.abs() < 0.001 && (last - 1.0).abs() < 0.001;
    // -90 becomes 270, and a full turn becomes 0.
    fits.then(|| short(a.atan2(-c).to_degrees().rem_euclid(360.0)) % 360.0)
}

/// A line has no height, but a gradient can still run along it.
fn drawn(size: Size) -> Size {
    let side = |length: f64| if length > 0.0 { length } else { 1.0 };
    Size::new(side(size.width), side(size.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_are_those_of_css() {
        let size = Size::new(300.0, 100.0);
        for wanted in [0.0, 30.0, 90.0, 135.0, 180.0, 200.5, 270.0, 359.0] {
            let mut gradient = Gradient::new(GradientKind::Linear, vec![]);
            gradient.transform = along(wanted, size);
            assert_eq!(angle(&gradient, size), Some(wanted));
        }
        // To the right, from edge to edge.
        let ends = along(90.0, size) * Point::ZERO;
        assert!((ends - Point::new(0.0, 0.5)).hypot() < 1e-9, "{ends:?}");
        // As the app creates them.
        let mut usual = Gradient::new(GradientKind::Linear, vec![]);
        assert_eq!(angle(&usual, size), Some(DOWN));
        usual.transform = Affine::translate((0.1, 0.0)) * along(90.0, size);
        assert_eq!(angle(&usual, size), None);
        usual.transform = Affine::scale(0.0);
        assert_eq!(angle(&usual, size), None);
    }
}
