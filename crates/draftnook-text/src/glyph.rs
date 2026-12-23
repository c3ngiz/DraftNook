//! The outlines of glyphs, read from the font files.

use std::sync::Arc;

use cosmic_text::{CacheKey, CacheKeyFlags, LayoutGlyph};
use draftnook_doc::Color;
use draftnook_doc::kurbo::{Affine, BezPath};
use swash::scale::ScaleContext;
use swash::scale::outline::Outline;
use swash::zeno::{Angle, Command, PathData, Transform};
use swash::{FontRef, tag_from_bytes};

use crate::fonts::State;

/// Outlines are read in this size and then scaled, so there is only one for all sizes.
pub(crate) const OUTLINE_SIZE: f64 = 1000.0;

/// How far letters lean if a font has no italic ones, in degrees.
pub const LEAN: f32 = 14.0;

/// Both are empty for glyphs without a shape, like the space.
#[derive(Debug, Default)]
pub(crate) struct GlyphShape {
    pub outline: BezPath,
    /// Used instead of the outline if the glyph has its own colors.
    pub layers: Vec<(BezPath, Color)>,
}

pub(crate) fn shape(state: &mut State, glyph: &LayoutGlyph) -> Arc<GlyphShape> {
    let flags = glyph.cache_key_flags;
    let size = OUTLINE_SIZE as f32;
    let weight = glyph.font_weight;
    let origin = (0.0, 0.0);
    let (key, ..) = CacheKey::new(glyph.font_id, glyph.glyph_id, size, origin, weight, flags);
    if let Some(shape) = state.shapes.get(&key) {
        return Arc::clone(shape);
    }
    let shape = Arc::new(read(state, glyph).unwrap_or_default());
    state.shapes.insert(key, Arc::clone(&shape));
    shape
}

fn read(state: &mut State, glyph: &LayoutGlyph) -> Option<GlyphShape> {
    let font = state.system.get_font(glyph.font_id, glyph.font_weight)?;
    let font = font.as_swash();
    // Without hinting, which would move the lines of a glyph to whole pixels of one size.
    let mut scaler = state
        .scaler
        .builder(font)
        .size(OUTLINE_SIZE as f32)
        .variations([(tag_from_bytes(b"wght"), f32::from(glyph.font_weight.0))])
        .build();
    let id = glyph.glyph_id;
    if let Some(outline) = scaler.scale_color_outline(id) {
        let layers = (0..outline.len()).filter_map(|index| {
            let layer = outline.get(index)?;
            Some((path(layer.path()), color(font, layer.color_index())))
        });
        let layers = layers.collect();
        return Some(GlyphShape {
            outline: BezPath::new(),
            layers,
        });
    }
    let mut outline: Outline = scaler.scale_outline(id)?;
    if glyph.cache_key_flags.contains(CacheKeyFlags::FAKE_ITALIC) {
        let lean = Transform::skew(Angle::from_degrees(LEAN), Angle::from_degrees(0.0));
        outline.transform(&lean);
    }
    Some(GlyphShape {
        outline: path(outline.path()),
        layers: vec![],
    })
}

/// The shape of a character in this font, in a square of 1 × 1. For fonts that contain
/// icons instead of letters.
pub fn icon(font: &[u8], character: char) -> Option<BezPath> {
    let font = FontRef::from_index(font, 0)?;
    let mut context = ScaleContext::new();
    let mut scaler = context.builder(font).size(OUTLINE_SIZE as f32).build();
    let outline = scaler.scale_outline(font.charmap().map(character))?;
    Some(Affine::scale(1.0 / OUTLINE_SIZE) * path(outline.path()))
}

/// shortcut: a layer in "the color of the text" is black. Give the layout the color of the
/// layer when a font needs that.
fn color(font: FontRef, index: Option<u16>) -> Color {
    let palette = font.color_palettes().next();
    let bytes = match (palette, index) {
        (Some(palette), Some(index)) if index < palette.len() => palette.get(index),
        _ => [0, 0, 0, 255],
    };
    Color::new(bytes.map(|byte| f32::from(byte) / 255.0))
}

fn path(outline: impl PathData) -> BezPath {
    let mut path = BezPath::new();
    // Fonts count upward, and the canvas counts downward.
    let point = |x: f32, y: f32| (f64::from(x), -f64::from(y));
    for command in outline.commands() {
        match command {
            Command::MoveTo(to) => path.move_to(point(to.x, to.y)),
            Command::LineTo(to) => path.line_to(point(to.x, to.y)),
            Command::QuadTo(control, to) => {
                path.quad_to(point(control.x, control.y), point(to.x, to.y));
            }
            Command::CurveTo(first, second, to) => {
                let (first, second) = (point(first.x, first.y), point(second.x, second.y));
                path.curve_to(first, second, point(to.x, to.y));
            }
            Command::Close => path.close_path(),
        }
    }
    path
}
