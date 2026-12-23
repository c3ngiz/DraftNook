use std::ops::Range;
use std::sync::Arc;

use cosmic_text::{
    Align, Attrs, Buffer, Family, LayoutGlyph, Metrics, Shaping, Style, Weight, Wrap,
};
use draftnook_doc::kurbo::{Affine, BezPath, Rect, Shape, Size};
use draftnook_doc::{Color, TextAlign, TextContent, TextSizing};

use crate::fonts::State;
use crate::glyph::{self, GlyphShape, OUTLINE_SIZE};

/// Text with final positions. (0, 0) is the top left corner of the layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLayout {
    /// How much room the text needs.
    pub size: Size,
    /// From top to bottom. There is always at least one.
    pub lines: Vec<Line>,
    /// The outlines of all glyphs that take the color of the layer.
    pub path: BezPath,
    /// Emoji bring their own colors. From back to front.
    pub colored: Vec<(BezPath, Color)>,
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
    shape: Arc<GlyphShape>,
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
    let mut colored = vec![];
    let scale = Affine::scale(content.size / OUTLINE_SIZE);
    for glyph in glyphs {
        let place = Affine::translate((glyph.x + offsets[glyph.line], glyph.y));
        path.extend(place * scale * &glyph.shape.outline);
        let layers = glyph.shape.layers.iter();
        colored.extend(layers.map(|(outline, color)| (place * scale * outline, *color)));
    }
    TextLayout {
        size: Size::new(widest, lines.last().map_or(0.0, |line| line.rect.y1)),
        lines,
        bounds: colored
            .iter()
            .map(|(path, _)| path)
            .chain([&path])
            .filter(|path| !path.is_empty())
            .map(Shape::bounding_box)
            .reduce(|all, path| all.union(path))
            .unwrap_or_default(),
        path,
        colored,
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
    let automatic = TextContent::LINE_HEIGHT * content.size;
    let height = content.line_height.unwrap_or(automatic);
    let top = lines
        .last()
        .map_or(0.0, |line| line.rect.y1 + content.paragraph_spacing);
    let mut buffer = Buffer::new_empty(Metrics::new(content.size as f32, height as f32));
    buffer.set_size(width.map(|width| width as f32), None);
    buffer.set_wrap(match width {
        Some(_) => Wrap::WordOrGlyph,
        None => Wrap::None,
    });
    let (family, weight) = state.resolve(&content.family, content.weight);
    let style = if content.italic {
        Style::Italic
    } else {
        Style::Normal
    };
    let mut attrs = Attrs::new()
        .family(Family::Name(&family))
        .weight(Weight(weight))
        .style(style);
    if content.letter_spacing != 0.0 {
        attrs = attrs.letter_spacing((content.letter_spacing / 100.0) as f32);
    }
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
                shape: glyph::shape(state, glyph),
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
    fn spacing_adds_room() {
        let plain = TextContent::new("One\nTwo");
        let wide = TextContent {
            letter_spacing: 50.0,
            paragraph_spacing: 10.0,
            ..plain.clone()
        };
        let (old, new) = (size(&plain), size(&wide));
        // Each of the three letters gets half of the size of 16.
        assert!((new.width - old.width - 24.0).abs() < 0.01, "{new:?}");
        assert!((new.height - old.height - 10.0).abs() < 0.01, "{new:?}");
    }

    #[test]
    fn italic_letters_lean_to_the_right() {
        let plain = TextContent::new("l");
        let italic = TextContent {
            italic: true,
            ..plain.clone()
        };
        let fonts = Fonts::new();
        let [plain, italic] = [plain, italic].map(|content| fonts.layout(&content, Size::ZERO));
        assert_eq!(plain.size, italic.size);
        assert!(italic.bounds.width() > plain.bounds.width() + 1.0);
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
