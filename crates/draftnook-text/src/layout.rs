//! Turns a text into lines with final positions.

use std::ops::Range;
use std::sync::Arc;

use cosmic_text::{
    Align, Attrs, Buffer, Ellipsize, EllipsizeHeightLimit, Family, FeatureTag, FontFeatures,
    LayoutGlyph, LayoutRun, Metrics, Shaping, Style, Weight, Wrap,
};
use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Shape, Size, Vec2};
use draftnook_doc::{Color, TextAlign, TextContent, TextList, TextSizing, VerticalAlign};

use crate::case::Shown;
use crate::fonts::State;
use crate::glyph::{self, GlyphShape, OUTLINE_SIZE};
use crate::run::{self, RunGlyph, TextRun};

// All of these are relative to the size of the font.
/// Between a bullet or number and the text.
const LIST_GAP: f64 = 0.5;
const DECORATION_WIDTH: f64 = 0.07;
/// Below the baseline.
const UNDERLINE: f64 = 0.13;
const STRIKETHROUGH: f64 = -0.27;

/// Text with final positions. (0, 0) is the top left corner of the layer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextLayout {
    /// How much room the text needs.
    pub size: Size,
    /// From top to bottom. There is always at least one.
    pub lines: Vec<Line>,
    /// The outlines of all glyphs that take the color of the layer.
    pub path: BezPath,
    /// Where each glyph starts in the elements of `path`, and where the last one ends. After
    /// that come the lines under and through the text.
    pub glyphs: Vec<usize>,
    /// The same glyphs as text.
    pub runs: Vec<TextRun>,
    /// Emoji bring their own colors. From back to front.
    pub colored: Vec<(BezPath, Color)>,
    /// What the outlines cover. Some letters reach out of their line.
    pub bounds: Rect,
}

impl TextLayout {
    /// The same layout, but only with the glyphs of some characters. `is_shown` gets the
    /// place of a character in the text. Lines and size stay, and lists lose their markers.
    pub fn only(&self, is_shown: impl Fn(usize) -> bool) -> Self {
        let elements = self.path.elements();
        let glyphs = self.runs.iter().flat_map(|run| {
            let glyphs = run.glyphs.iter();
            glyphs.map(move |glyph| (run, glyph))
        });
        let mut only = Self {
            path: BezPath::new(),
            glyphs: vec![0],
            runs: vec![],
            ..self.clone()
        };
        let mut was_shown = false;
        for (ends, (run, glyph)) in self.glyphs.windows(2).zip(glyphs) {
            let index = self.index_of(glyph);
            let is_new_run = !was_shown || glyph.range.start == 0;
            was_shown = index.is_some_and(&is_shown);
            if !was_shown {
                continue;
            }
            only.path.extend(elements[ends[0]..ends[1]].iter().copied());
            only.glyphs.push(only.path.elements().len());
            if is_new_run {
                only.runs.push(TextRun {
                    text: String::new(),
                    glyphs: vec![],
                    ..run.clone()
                });
            }
            if let Some(last) = only.runs.last_mut() {
                let start = last.text.len();
                last.text.push_str(&run.text[glyph.range.clone()]);
                last.glyphs.push(RunGlyph {
                    range: start..last.text.len(),
                    ..glyph.clone()
                });
            }
        }
        only
    }

    /// The place of the character in the text that this glyph shows.
    fn index_of(&self, glyph: &RunGlyph) -> Option<usize> {
        let mut lines = self.lines.iter();
        let y = glyph.origin.y;
        let line = lines.find(|line| line.rect.y0 <= y && y < line.rect.y1)?;
        let middle = glyph.origin.x + glyph.width / 2.0;
        let mut clusters = line.clusters.iter();
        let cluster = clusters.find(|cluster| cluster.left <= middle && middle <= cluster.right)?;
        Some(cluster.range.start)
    }

    /// The lines under and through the text, which are part of `path`.
    pub fn decoration(&self) -> BezPath {
        let start = self.glyphs.last().copied().unwrap_or(0);
        BezPath::from_vec(self.path.elements()[start..].to_vec())
    }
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
    place: Point,
}

pub(crate) fn layout(state: &mut State, content: &TextContent, size: Size) -> TextLayout {
    let width = (content.sizing != TextSizing::AutoWidth).then_some(size.width);
    let paragraphs: Vec<_> = content.text.split('\n').collect();
    let markers: Vec<_> = (1..=paragraphs.len())
        .filter_map(|number| marker(content.list, number))
        .map(|text| shape(state, content, &text, None, usize::MAX))
        .collect();
    let widest = markers.iter().map(line_width).fold(0.0, f64::max);
    let indent = if markers.is_empty() {
        0.0
    } else {
        widest + LIST_GAP * content.size
    };

    let max_lines = content.max_lines.map_or(usize::MAX, |lines| lines as usize);
    let count = paragraphs.len();
    let mut result = Lines::default();
    let mut start = 0;
    for (index, paragraph) in paragraphs.into_iter().enumerate() {
        let first = result.lines.len();
        if first >= max_lines {
            break;
        }
        let source = Paragraph {
            text: paragraph,
            start,
            max_lines: max_lines - first,
            is_last: index + 1 == count,
        };
        // Without any room, each letter gets its own line.
        let room = width.map(|width| (width - indent).max(0.0));
        result.add_paragraph(state, content, &source, indent, room);
        if let (Some(marker), Some(line)) = (markers.get(index), result.lines.get(first)) {
            let x = widest - line_width(marker);
            let baseline = line.baseline;
            for run in marker.layout_runs() {
                result.add_glyphs(state, content, &run, first, x, baseline);
            }
        }
        start += paragraph.len() + 1;
    }
    result.finish(content, width, size.height)
}

fn marker(list: TextList, number: usize) -> Option<String> {
    match list {
        TextList::None => None,
        TextList::Bullets => Some("•".to_owned()),
        TextList::Numbers => Some(format!("{number}.")),
    }
}

fn line_width(buffer: &Buffer) -> f64 {
    let widths = buffer.layout_runs().map(|run| f64::from(run.line_w));
    widths.fold(0.0, f64::max)
}

/// cosmic-text leaves the space of the line break at the start of the line that it cuts off.
/// Also returns how much room it took on the left.
fn without_blank(run: LayoutRun) -> (LayoutRun, f64) {
    let is_blank = |glyph: &&LayoutGlyph| run.text[glyph.start..glyph.end].trim().is_empty();
    // The first glyph is where reading starts, also from right to left.
    let count = run.glyphs.iter().take_while(is_blank).count();
    let (blank, glyphs) = run.glyphs.split_at(count);
    let blank: f32 = blank.iter().map(|glyph| glyph.w).sum();
    let left = if run.rtl { 0.0 } else { f64::from(blank) };
    let line_w = run.line_w - blank;
    (
        LayoutRun {
            glyphs,
            line_w,
            ..run
        },
        left,
    )
}

struct Paragraph<'a> {
    text: &'a str,
    /// Where it starts in the text of the layer.
    start: usize,
    /// At least one.
    max_lines: usize,
    is_last: bool,
}

/// Turns one paragraph into glyphs. `width` is where its lines end.
fn shape(
    state: &mut State,
    content: &TextContent,
    text: &str,
    width: Option<f64>,
    max_lines: usize,
) -> Buffer {
    let height = content.used_line_height();
    let mut buffer = Buffer::new_empty(Metrics::new(content.size as f32, height as f32));
    buffer.set_size(width.map(|width| width as f32), None);
    buffer.set_wrap(match width {
        Some(_) => Wrap::WordOrGlyph,
        None => Wrap::None,
    });
    if width.is_some() && max_lines != usize::MAX {
        let limit = EllipsizeHeightLimit::Lines(max_lines);
        buffer.set_ellipsize(Ellipsize::End(limit));
    }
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
    if content.tabular_numbers {
        let mut features = FontFeatures::new();
        features.enable(FeatureTag::new(b"tnum"));
        attrs = attrs.font_features(features);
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
    buffer
}

/// Collects lines and glyphs before they are aligned.
#[derive(Default)]
struct Lines {
    lines: Vec<Line>,
    glyphs: Vec<Glyph>,
    /// With the number of their line.
    runs: Vec<(usize, TextRun)>,
}

impl Lines {
    fn add_paragraph(
        &mut self,
        state: &mut State,
        content: &TextContent,
        paragraph: &Paragraph,
        indent: f64,
        width: Option<f64>,
    ) {
        let Paragraph {
            text,
            start,
            max_lines,
            is_last,
        } = *paragraph;
        let height = content.used_line_height();
        let above = self.lines.last();
        let top = above.map_or(0.0, |line| line.rect.y1 + content.paragraph_spacing);
        let shown = Shown::new(text, content.case);
        let stored = |range: Range<usize>| {
            let range = shown.stored(range);
            // The "…" is not part of the document.
            start + range.start.min(text.len())..start + range.end.min(text.len())
        };
        let mut buffer = shape(state, content, &shown.text, width, usize::MAX);
        let count = buffer.layout_runs().count();
        let mut is_cut = count > max_lines;
        if is_cut {
            buffer = shape(state, content, &shown.text, width, max_lines);
        } else if !is_last && count == max_lines {
            // This paragraph fits, but the next one is hidden.
            let text = format!("{}…", shown.text);
            buffer = shape(state, content, &text, width, max_lines);
            is_cut = true;
        }
        let runs = buffer.layout_runs().enumerate().map(|(index, run)| {
            let is_last = index + 1 == max_lines;
            match is_cut && is_last && index > 0 {
                true => without_blank(run),
                false => (run, 0.0),
            }
        });
        let runs: Vec<_> = runs.collect();

        // A line reaches to the start of the next one. The space between them has no
        // glyph, but still belongs to the text.
        let end = start + text.len();
        let starts = runs.iter().skip(1).map(|(run, _)| {
            let first = run.glyphs.iter().map(|glyph| glyph.start).min();
            first.map_or(end, |first| stored(first..first).start)
        });
        let mut ends: Vec<_> = starts.chain([end]).collect();
        ends.reverse();
        let mut next = start;
        for (index, (run, left)) in runs.iter().enumerate() {
            let range = next..ends.pop().unwrap_or(next).max(next);
            next = range.end;
            let line_top = top + index as f64 * height;
            let baseline = line_top + f64::from(run.line_y - run.line_top);
            let mut line = Line {
                range,
                rect: Rect::new(
                    *left,
                    line_top,
                    left + f64::from(run.line_w),
                    line_top + height,
                ),
                baseline,
                clusters: clusters(run.glyphs, stored),
            };
            let x = indent - left;
            line.shift(Vec2::new(x, 0.0));
            self.add_glyphs(state, content, run, self.lines.len(), x, baseline);
            self.lines.push(line);
        }
    }

    fn add_glyphs(
        &mut self,
        state: &mut State,
        content: &TextContent,
        run: &LayoutRun,
        line: usize,
        x: f64,
        baseline: f64,
    ) {
        let place = |glyph: &LayoutGlyph| {
            let size = f64::from(glyph.font_size);
            Point::new(
                x + f64::from(glyph.x) + size * f64::from(glyph.x_offset),
                baseline + f64::from(glyph.y) - size * f64::from(glyph.y_offset),
            )
        };
        for glyph in run.glyphs {
            self.glyphs.push(Glyph {
                line,
                shape: glyph::shape(state, glyph),
                place: place(glyph),
            });
        }
        let runs = run::runs(state, content, run.text, run.glyphs, place);
        self.runs.extend(runs.into_iter().map(|run| (line, run)));
    }

    /// Aligns everything. `width` is the one of the layer, if it does not follow the text.
    fn finish(self, content: &TextContent, width: Option<f64>, height: f64) -> TextLayout {
        let Self {
            mut lines,
            glyphs,
            mut runs,
        } = self;
        let widest = lines.iter().map(|line| line.rect.x1).fold(0.0, f64::max);
        let size = Size::new(widest, lines.last().map_or(0.0, |line| line.rect.y1));
        let free = match content.sizing {
            TextSizing::Fixed => height - size.height,
            // The height follows the text.
            _ => 0.0,
        };
        let down = match content.vertical {
            VerticalAlign::Top => 0.0,
            VerticalAlign::Middle => free / 2.0,
            VerticalAlign::Bottom => free,
        };
        let offsets: Vec<_> = lines
            .iter()
            .map(|line| {
                let free = width.unwrap_or(widest) - line.rect.x1;
                Vec2::new(offset(content.align, free), down)
            })
            .collect();
        for (line, offset) in lines.iter_mut().zip(&offsets) {
            line.shift(*offset);
        }
        let mut path = BezPath::new();
        let mut colored = vec![];
        let mut starts = vec![0];
        let scale = Affine::scale(content.size / OUTLINE_SIZE);
        for glyph in glyphs {
            let place = glyph.place + offsets[glyph.line];
            let place = Affine::translate(place.to_vec2()) * scale;
            path.extend(place * &glyph.shape.outline);
            starts.push(path.elements().len());
            let layers = glyph.shape.layers.iter();
            colored.extend(layers.map(|(outline, color)| (place * outline, *color)));
        }
        add_decoration(&mut path, content, &lines);
        for (line, run) in &mut runs {
            for glyph in &mut run.glyphs {
                glyph.origin += offsets[*line];
            }
        }
        let all = colored.iter().map(|(path, _)| path).chain([&path]);
        let all = all.filter(|path| !path.is_empty()).map(Shape::bounding_box);
        TextLayout {
            size,
            lines,
            bounds: all.reduce(|all, path| all.union(path)).unwrap_or_default(),
            path,
            glyphs: starts,
            runs: runs.into_iter().map(|(_, run)| run).collect(),
            colored,
        }
    }
}

fn add_decoration(path: &mut BezPath, content: &TextContent, lines: &[Line]) {
    // Where the turns of two shapes in one path are opposite, they cut holes into each
    // other. Fonts differ in how their outlines turn.
    let is_reversed = path.area() < 0.0;
    let half = DECORATION_WIDTH * content.size / 2.0;
    let places = [
        (content.underline, UNDERLINE),
        (content.strikethrough, STRIKETHROUGH),
    ];
    for (_, place) in places.into_iter().filter(|(is_on, _)| *is_on) {
        for line in lines.iter().filter(|line| line.rect.width() > 0.0) {
            let y = line.baseline + place * content.size;
            let (mut from, mut to) = (y - half, y + half);
            if is_reversed {
                (from, to) = (to, from);
            }
            path.move_to((line.rect.x0, from));
            path.line_to((line.rect.x1, from));
            path.line_to((line.rect.x1, to));
            path.line_to((line.rect.x0, to));
            path.close_path();
        }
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
    fn shift(&mut self, offset: Vec2) {
        self.rect = self.rect + offset;
        self.baseline += offset.y;
        for cluster in &mut self.clusters {
            cluster.left += offset.x;
            cluster.right += offset.x;
        }
    }
}

/// Glyphs that belong together, like a letter and its accent, share one range.
/// `stored` finds the bytes of the document for a part of the shown text.
fn clusters(glyphs: &[LayoutGlyph], stored: impl Fn(Range<usize>) -> Range<usize>) -> Vec<Cluster> {
    let mut clusters: Vec<Cluster> = vec![];
    for glyph in glyphs {
        let range = stored(glyph.start..glyph.end);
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
    fn runs_know_the_text_of_their_glyphs() {
        let mut content = TextContent::new("Größe\nab");
        content.list = TextList::Numbers;
        content.align = TextAlign::Right;
        let layout = Fonts::new().layout(&content, Size::ZERO);
        let texts: Vec<_> = layout.runs.iter().map(|run| &run.text[..]).collect();
        assert_eq!(texts, ["Größe", "1.", "ab", "2."]);
        let run = &layout.runs[0];
        assert_eq!((&run.family[..], run.font.weight), ("Inter", 400));
        let letters = run
            .glyphs
            .iter()
            .map(|glyph| &run.text[glyph.range.clone()]);
        assert!(letters.eq(["G", "r", "ö", "ß", "e"]));
        let baselines = layout.lines.iter().map(|line| line.baseline);
        let starts = [0, 2].map(|index| layout.runs[index].glyphs[0].origin.y);
        assert!(baselines.eq(starts));
        let last = run.glyphs.last().unwrap();
        assert!((last.origin.x + last.width - layout.lines[0].rect.x1).abs() < 0.01);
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
    fn tabular_numbers_all_have_the_same_width() {
        let fonts = Fonts::default();
        let width = |text: &str, tabular_numbers| {
            let content = TextContent {
                tabular_numbers,
                ..TextContent::new(text)
            };
            fonts.layout(&content, Size::ZERO).size.width
        };
        assert!(width("111", false) < width("888", false) - 1.0);
        for digit in '0'..='9' {
            let digits = digit.to_string().repeat(3);
            assert_eq!(width(&digits, true), width("888", true), "{digit}");
        }
        assert_eq!(width("Total", true), width("Total", false));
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
    fn a_changed_case_keeps_the_positions() {
        let mut content = TextContent::new("straße\nßx");
        content.case = draftnook_doc::TextCase::Upper;
        let layout = Fonts::new().layout(&content, Size::ZERO);
        assert_eq!(layout.lines[0].range, 0..7);
        let text = &content.text;
        // Clicking on either half of "SS" finds the start or the end of "ß".
        for index in [0, 4, 6, 7, 8, 10, 11] {
            let caret = layout.caret(text, index);
            assert_eq!(layout.index_at(text, caret.center()), index);
        }
        let both = layout.selection(text, 4..6)[0].width();
        let one = layout.selection(text, 0..1)[0].width();
        assert!(both > 1.8 * one, "{both} {one}");
    }

    #[test]
    fn text_can_stand_at_the_bottom() {
        let mut content = TextContent::new("One\nTwo");
        content.sizing = TextSizing::Fixed;
        let fonts = Fonts::new();
        let mut baseline = |vertical| {
            content.vertical = vertical;
            let layout = fonts.layout(&content, Size::new(100.0, 138.4));
            layout.lines[0].baseline
        };
        let top = baseline(VerticalAlign::Top);
        assert!((baseline(VerticalAlign::Middle) - top - 50.0).abs() < 0.01);
        assert!((baseline(VerticalAlign::Bottom) - top - 100.0).abs() < 0.01);
    }

    #[test]
    fn a_list_is_indented_and_wrapped_lines_too() {
        let mut content = TextContent::new("Größe ändern: Über uns\n\nEnde");
        content.sizing = TextSizing::AutoHeight;
        content.list = TextList::Numbers;
        let layout = Fonts::new().layout(&content, Size::new(140.0, 0.0));
        assert_eq!(layout.lines.len(), 4);
        let indent = layout.lines[0].rect.x0;
        assert!(indent > 16.0, "{indent}");
        assert!(layout.lines.iter().all(|line| line.rect.x0 == indent));
        assert!(layout.lines.iter().all(|line| line.rect.x1 <= 140.0));
        assert!((0.0..indent / 2.0).contains(&layout.bounds.x0));
    }

    #[test]
    fn long_text_ends_with_an_ellipsis() {
        let fonts = Fonts::new();
        let glyphs = |text: &str, max_lines| {
            let mut content = TextContent::new(text);
            content.sizing = TextSizing::AutoHeight;
            content.max_lines = max_lines;
            let layout = fonts.layout(&content, Size::new(120.0, 0.0));
            assert!(layout.size.width <= 120.0);
            // Each letter has its own outlines, and "…" has three.
            let dots = layout.path.subpaths().count();
            (layout.lines.len(), dots)
        };
        let (all, _) = glyphs("Größe ändern: Über uns, schöne Grüße", None);
        assert_eq!(all, 3);
        for lines in [1, 2] {
            let (count, _) = glyphs("Größe ändern: Über uns, schöne Grüße", Some(lines));
            assert_eq!(count, lines as usize);
        }
        // One that just fits stays as it is.
        assert_eq!(glyphs("Kurz", Some(1)), glyphs("Kurz", None));
        // Hidden paragraphs count, too.
        assert_eq!(glyphs("l\nl", Some(1)), (1, 1 + 3));
        assert_eq!(glyphs("l\nl", Some(2)), (2, 2));
    }

    #[test]
    fn a_cut_line_starts_like_the_others() {
        let fonts = Fonts::new();
        let layout = |text: &str, max_lines| {
            let mut content = TextContent::new(text);
            content.sizing = TextSizing::AutoHeight;
            content.max_lines = max_lines;
            fonts.layout(&content, Size::new(120.0, 0.0))
        };
        for text in [
            "lllll lllll lllll lllll lllll lllll lllll lllll lllll lllll lllll",
            "سلام سلام سلام سلام سلام سلام سلام سلام سلام سلام سلام",
        ] {
            let whole = layout(text, None);
            assert!(whole.lines.len() > 2);
            let cut = layout(text, Some(2));
            let [whole_line, line] = [&whole, &cut].map(|layout| &layout.lines[1]);
            assert_eq!(line.range.start, whole_line.range.start);
            assert_eq!(line.rect.x0, 0.0);
            let left = |line: &Line| {
                line.clusters
                    .iter()
                    .map(|part| part.left)
                    .fold(99.0, f64::min)
            };
            assert_eq!(left(line), 0.0, "{text}");
            assert!(line.rect.x1 <= 120.0);
            // As many lines as the text has are no reason to cut it.
            let count = whole.lines.len() as u32;
            assert_eq!(layout(text, Some(count)).lines, whole.lines);
        }
    }

    #[test]
    fn a_line_through_letters_cuts_no_holes() {
        let mut content = TextContent::new("l");
        let fonts = Fonts::new();
        let plain = fonts.layout(&content, Size::ZERO);
        content.strikethrough = true;
        let layout = fonts.layout(&content, Size::ZERO);
        let y = layout.lines[0].baseline + STRIKETHROUGH * content.size;
        assert!(
            layout
                .path
                .winding((plain.bounds.center().x, y).into())
                .abs()
                > 1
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

    #[test]
    fn parts_of_a_text_can_be_shown_alone() {
        let content = TextContent::new("let ä = 1;\nlet b");
        let all = Fonts::new().layout(&content, Size::ZERO);
        let is_let = |index: usize| index < 3 || (12..15).contains(&index);
        let (only, rest) = (all.only(is_let), all.only(|index| !is_let(index)));
        let texts: Vec<_> = only.runs.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ["let", "let"]);
        // Nothing moves or gets lost.
        assert_eq!((only.size, &only.lines), (all.size, &all.lines));
        let count = |layout: &TextLayout| (layout.path.elements().len(), layout.glyphs.len() - 1);
        let (a, b, both) = (count(&only), count(&rest), count(&all));
        assert_eq!((a.0 + b.0, a.1 + b.1), both);
    }
}
