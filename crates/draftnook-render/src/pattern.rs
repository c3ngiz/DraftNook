//! Fills with a repeated layer.

use draftnook_doc::kurbo::{Affine, Size};
use draftnook_scene::Scene;
use tiny_skia::Pixmap;

/// shortcut: larger tiles get blurry when zooming in far. Draw only the visible part of a
/// tile if that ever disturbs.
const MAX_TILE: f64 = 2048.0;

/// Draws the source once, together with the gap after it. The transform leads from the
/// pixels of the tile to the source. `zoom` says how many pixels one unit of the source
/// takes.
pub fn tile(source: &Scene, spacing: f64, zoom: f64) -> Option<(Pixmap, Affine)> {
    let bounds = source.items.first()?.bounds();
    let period = bounds.size() + Size::new(spacing, spacing);
    if period.is_zero_area() {
        return None;
    }
    // Whole pixels, so that no seams are visible between the tiles.
    let pixels = |length: f64| (length * zoom).round().clamp(1.0, MAX_TILE);
    let (width, height) = (pixels(period.width), pixels(period.height));
    let zoom = Affine::scale_non_uniform(width / period.width, height / period.height);
    let view = zoom * Affine::translate(-bounds.origin().to_vec2());
    let tile = crate::render(source, view, width as u32, height as u32)?;
    Some((tile, zoom.inverse()))
}
