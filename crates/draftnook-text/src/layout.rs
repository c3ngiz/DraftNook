use std::ops::Range;
use std::sync::Arc;

use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, CacheKeyFlags, Command, Family, LayoutGlyph, Metrics, Shaping,
    Weight, Wrap,
};
use draftnook_doc::kurbo::{Affine, BezPath, Rect, Shape, Size};
use draftnook_doc::{TextAlign, TextContent, TextSizing};

use crate::fonts::State;

/// The automatic line height, relative to the size of the font.
const LINE_HEIGHT: f64 = 1.2;

/// Outlines are read in this size and then scaled, so there is only one for all sizes.
const OUTLINE_SIZE: f64 = 1000.0;

/// Text with final positions. (0, 0) is the top left corner of the layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLayout {
    /// How much room the text needs.
    pub size: Size,
    /// From top to bottom. There is always at least one.
    pub lines: Vec<Line>,
    /// The outlines of all glyphs.
    pub path: BezPath,
    /// What the outlines cover. Some letters reach out of their line.
    pub bounds: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The part of the text in this line, in bytes, without the `\n` at its end.
    pub range: Range<usize>,
    pub rect: Rect,
    /// The height at which the letters stand.
    pub baseline: f64,
    pub(crate) clusters: Vec<Cluster>,
}

/// The smallest part of a line that has its own place. Usually this is one character, but
/// some fonts draw several as one glyph, and an accent can be a character of its own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cluster {
    pub range: Range<usize>,
    pub left: f64,
    pub right: f64,
    /// Whether this part is read from right to left, like Arabic.
    pub backward: bool,
}

/// A glyph with the place of its origin, which is on the baseline.
struct Glyph {
    line: usize,
    outline: Arc<BezPath>,
    x: f64,
    y: f64,
}

pub(crate) fn layout(state: &mut State, content: &TextContent, size: Size) -> TextLayout {
    let width = (content.sizing != TextSizing::AutoWidth).then_some(size.width);
    let mut lines = vec![];
    let mut glyphs = vec![];
    let mut start = 0;
    for paragraph in content.text.split('\n') {
        add_paragraph(
            state,
            content,
            paragraph,
            start,
            width,
            &mut lines,
            &mut glyphs,
        );
        start += paragraph.len() + 1;
    }

    let widest = lines.iter().map(|line| line.rect.width());
    let widest = widest.fold(0.0, f64::max);
    let offsets: Vec<_> = lines
        .iter()
        .map(|line| offset(content.align, width.unwrap_or(widest) - line.rect.width()))
        .collect();
    for (line, offset) in lines.iter_mut().zip(&offsets) {
        line.shift(*offset);
    }
    let mut path = BezPath::new();
    let scale = Affine::scale(content.size / OUTLINE_SIZE);
    for glyph in glyphs {
        let place = Affine::translate((glyph.x + offsets[glyph.line], glyph.y));
        path.extend(place * scale * glyph.outline.as_ref());
    }
    TextLayout {
        size: Size::new(widest, lines.last().map_or(0.0, |line| line.rect.y1)),
        lines,
        bounds: path.bounding_box(),
        path,
    }
}

fn add_paragraph(
    state: &mut State,
    content: &TextContent,
    text: &str,
    start: usize,
    width: Option<f64>,
    lines: &mut Vec<Line>,
    glyphs: &mut Vec<Glyph>,
) {
    let height = content.line_height.unwrap_or(LINE_HEIGHT * content.size);
    let top = lines.last().map_or(0.0, |line| line.rect.y1);
    let mut buffer = Buffer::new_empty(Metrics::new(content.size as f32, height as f32));
    buffer.set_size(width.map(|width| width as f32), None);
    buffer.set_wrap(match width {
        Some(_) => Wrap::WordOrGlyph,
        None => Wrap::None,
    });
    let attrs = Attrs::new()
        .family(Family::Name(&content.family))
        .weight(Weight(content.weight));
    let align = match content.align {
        TextAlign::Justified if width.is_some() => Align::Justified,
        _ => Align::Left,
    };
    // cosmic-text would start new lines here, too. The replacements are just as long.
    let text = text
        .replace(['\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}'], " ")
        .replace('\u{85}', "\u{a0}")
        .replace(['\u{2028}', '\u{2029}'], "\u{2003}");
    buffer.set_text(&text, &attrs, Shaping::Advanced, Some(align));
    buffer.shape_until_scroll(&mut state.system, false);

    // A line reaches to the start of the next one. The space between them has no glyph,
    // but still belongs to the text.
    let starts = buffer.layout_runs().skip(1).map(|run| {
        let first = run.glyphs.iter().map(|glyph| glyph.start).min();
        start + first.unwrap_or(text.len())
    });
    let mut ends: Vec<_> = starts.chain([start + text.len()]).collect();
    ends.reverse();
    let mut next = start;
    for (index, run) in buffer.layout_runs().enumerate() {
        let clusters = clusters(run.glyphs, start);
        let range = next..ends.pop().unwrap_or(next).max(next);
        next = range.end;
        let line_top = top + index as f64 * height;
        let baseline = line_top + f64::from(run.line_y - run.line_top);
        for glyph in run.glyphs {
            let size = f64::from(glyph.font_size);
            glyphs.push(Glyph {
                line: lines.len(),
                outline: outline(state, glyph),
                x: f64::from(glyph.x) + size * f64::from(glyph.x_offset),
                y: baseline + f64::from(glyph.y) - size * f64::from(glyph.y_offset),
            });
        }
        lines.push(Line {
            range,
            rect: Rect::new(0.0, line_top, run.line_w.into(), line_top + height),
            baseline,
            clusters,
        });
    }
}

/// How far a line starts from the left if `free` is the room that it leaves.
fn offset(align: TextAlign, free: f64) -> f64 {
    match align {
        TextAlign::Left | TextAlign::Justified => 0.0,
        TextAlign::Center => free / 2.0,
        TextAlign::Right => free,
    }
}

impl Line {
    fn shift(&mut self, offset: f64) {
        self.rect.x0 += offset;
        self.rect.x1 += offset;
        for cluster in &mut self.clusters {
            cluster.left += offset;
            cluster.right += offset;
        }
    }
}

/// Glyphs that belong together, like a letter and its accent, share one range.
fn clusters(glyphs: &[LayoutGlyph], start: usize) -> Vec<Cluster> {
    let mut clusters: Vec<Cluster> = vec![];
    for glyph in glyphs {
        let range = start + glyph.start..start + glyph.end;
        let (left, right) = (f64::from(glyph.x), f64::from(glyph.x + glyph.w));
        match clusters.last_mut() {
            Some(last) if last.range == range => last.right = right,
            _ => clusters.push(Cluster {
                range,
                left,
                right,
                backward: glyph.level.is_rtl(),
            }),
        }
    }
    clusters
}

/// Empty for glyphs without a shape, like the space.
fn outline(state: &mut State, glyph: &LayoutGlyph) -> Arc<BezPath> {
    // Hinting would move the lines of a glyph to whole pixels of one size. This outline is
    // used for all sizes.
    let flags = glyph.cache_key_flags | CacheKeyFlags::DISABLE_HINTING;
    let size = OUTLINE_SIZE as f32;
    let weight = glyph.font_weight;
    let origin = (0.0, 0.0);
    let (key, ..) = CacheKey::new(glyph.font_id, glyph.glyph_id, size, origin, weight, flags);
    if let Some(outline) = state.outlines.get(&key) {
        return Arc::clone(outline);
    }
    let commands = state
        .scaler
        .get_outline_commands_uncached(&mut state.system, key);
    let mut path = BezPath::new();
    // Fonts count upward, and the canvas counts downward.
    let point = |x: f32, y: f32| (f64::from(x), -f64::from(y));
    for command in commands.as_deref().unwrap_or_default() {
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
    let outline = Arc::new(path);
    state.outlines.insert(key, Arc::clone(&outline));
    outline
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fonts;

    fn lines(content: &TextContent, width: f64) -> Vec<String> {
        let layout = Fonts::new().layout(content, Size::new(width, 0.0));
        let line = |line: &Line| content.text[line.range.clone()].to_owned();
        layout.lines.iter().map(line).collect()
    }

    fn size(content: &TextContent) -> Size {
        Fonts::new().layout(content, Size::ZERO).size
    }

    #[test]
    fn auto_width_only_breaks_at_new_lines() {
        let content = TextContent::new("Größe ändern:\nÜber uns\n");
        assert_eq!(lines(&content, 0.0), ["Größe ändern:", "Über uns", ""]);
        let size = size(&content);
        assert!((size.height - 3.0 * 19.2).abs() < 0.01, "{size:?}");
        assert!((90.0..120.0).contains(&size.width), "{size:?}");
    }

    #[test]
    fn auto_height_breaks_between_words() {
        let mut content = TextContent::new("Größe ändern: Über uns, schöne Grüße");
        content.sizing = TextSizing::AutoHeight;
        let lines = lines(&content, 120.0);
        assert_eq!(lines.concat(), content.text);
        assert_eq!(lines, ["Größe ändern: ", "Über uns, ", "schöne Grüße"]);
    }

    #[test]
    fn an_empty_text_has_one_line() {
        let layout = Fonts::new().layout(&TextContent::new(""), Size::ZERO);
        assert_eq!(layout.lines.len(), 1);
        assert_eq!(layout.lines[0].range, 0..0);
        assert_eq!((layout.size.width, layout.path.is_empty()), (0.0, true));
        assert!(layout.size.height > 0.0);
    }

    #[test]
    fn weight_and_size_change_the_width() {
        let regular = TextContent::new("Größe");
        let bold = TextContent {
            weight: 700,
            ..regular.clone()
        };
        let large = TextContent {
            size: 32.0,
            ..regular.clone()
        };
        let width = size(&regular).width;
        assert!(size(&bold).width > width);
        assert!((size(&large).width - 2.0 * width).abs() < 0.01);
    }

    #[test]
    fn alignment_moves_lines_and_glyphs() {
        let mut content = TextContent::new("Wide line\nil");
        let fonts = Fonts::new();
        let [left, center, right] =
            [TextAlign::Left, TextAlign::Center, TextAlign::Right].map(|align| {
                content.align = align;
                fonts.layout(&content, Size::ZERO)
            });
        let free = left.size.width - left.lines[1].rect.width();
        assert_eq!(center.lines[1].rect.x0, free / 2.0);
        assert_eq!(right.lines[1].rect.x0, free);
        assert_eq!(
            left.path.bounding_box().height(),
            right.path.bounding_box().height()
        );
        // Letters stand on the baseline and stay inside the text.
        let bounds = right.path.bounding_box();
        assert!(
            bounds.x0 > 0.0 && bounds.x1 < right.size.width,
            "{bounds:?}"
        );
        assert!(
            (bounds.y1 - right.lines[1].baseline).abs() < 0.5,
            "{bounds:?}"
        );
    }

    #[test]
    fn strange_texts_do_not_break_anything() {
        for text in [
            "👨‍👩‍👧‍👦",
            "e\u{301}",
            "سلام world",
            "a\r\nb\u{2028}c\u{85}d",
            "\u{0}\t",
        ] {
            let content = TextContent::new(text);
            let lines = lines(&content, 0.0);
            assert_eq!(lines.join("\n"), text);
        }
    }
}
