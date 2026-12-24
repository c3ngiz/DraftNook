//! What is known about the glyphs besides their outlines. File formats with real text
//! need it, so that others can select and search it.

use std::ops::Range;

use cosmic_text::{CacheKeyFlags, LayoutGlyph, fontdb};
use draftnook_doc::TextContent;
use draftnook_doc::kurbo::Point;

use crate::fonts::State;
use crate::glyph;

/// A font file with one of its weights. Belongs to the `Fonts` that it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FontId {
    pub(crate) id: fontdb::ID,
    pub weight: u16,
}

/// Glyphs in one line that share their font. A line needs several if a character is
/// missing in the chosen font.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub text: String,
    pub font: FontId,
    pub family: String,
    /// Asked for by the document. The font can also have no such letters.
    pub italic: bool,
    /// The font has no such letters, so normal ones lean.
    pub leans: bool,
    pub size: f64,
    /// Added after every letter.
    pub letter_spacing: f64,
    pub tabular_numbers: bool,
    /// From left to right, also for text that is read in the other direction.
    pub glyphs: Vec<RunGlyph>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunGlyph {
    /// The number in the font.
    pub id: u16,
    /// On the baseline, in the layer.
    pub origin: Point,
    pub width: f64,
    /// The part of the text of the run, in bytes.
    pub range: Range<usize>,
    /// Like an emoji. Its outlines are in `TextLayout::colored`.
    pub has_colors: bool,
}

/// `place` finds the origin of a glyph. `text` is the paragraph around them.
pub(crate) fn runs(
    state: &mut State,
    content: &TextContent,
    text: &str,
    glyphs: &[LayoutGlyph],
    place: impl Fn(&LayoutGlyph) -> Point,
) -> Vec<TextRun> {
    let is_same = |a: &LayoutGlyph, b: &LayoutGlyph| {
        (a.font_id, a.font_weight, a.level) == (b.font_id, b.font_weight, b.level)
    };
    let mut runs = vec![];
    for glyphs in glyphs.chunk_by(is_same) {
        let first = &glyphs[0];
        let start = glyphs.iter().map(|glyph| glyph.start).min();
        let end = glyphs.iter().map(|glyph| glyph.end).max();
        let start = start.unwrap_or(0);
        let part = text.get(start..end.unwrap_or(0)).unwrap_or_default();
        let face = state.system.db().face(first.font_id);
        let family = face.and_then(|face| face.families.first());
        let family = family.map_or_else(String::new, |(name, _)| name.clone());
        let glyph = |glyph: &LayoutGlyph| RunGlyph {
            id: glyph.glyph_id,
            origin: place(glyph),
            width: glyph.w.into(),
            range: glyph.start - start..glyph.end - start,
            has_colors: !glyph::shape(state, glyph).layers.is_empty(),
        };
        runs.push(TextRun {
            text: part.to_owned(),
            font: FontId {
                id: first.font_id,
                weight: first.font_weight.0,
            },
            family,
            italic: content.italic,
            leans: first.cache_key_flags.contains(CacheKeyFlags::FAKE_ITALIC),
            size: first.font_size.into(),
            letter_spacing: content.letter_spacing / 100.0 * content.size,
            tabular_numbers: content.tabular_numbers,
            glyphs: glyphs.iter().map(glyph).collect(),
        });
    }
    runs
}
