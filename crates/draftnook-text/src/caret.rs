//! Where the caret can stand, and how it moves.
//!
//! Positions are bytes, but only at the borders of what people see as one character.
//! "é" can be two characters for the computer and a family emoji seven.

use std::ops::Range;

use draftnook_doc::kurbo::{Point, Rect};
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use crate::layout::{Cluster, Line, TextLayout};

/// The end of the character after this position.
pub fn next(text: &str, index: usize) -> usize {
    let mut cursor = GraphemeCursor::new(index, text.len(), true);
    let next = cursor.next_boundary(text, 0);
    next.ok().flatten().unwrap_or(text.len())
}

pub fn previous(text: &str, index: usize) -> usize {
    let mut cursor = GraphemeCursor::new(index, text.len(), true);
    cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
}

/// The end of the word after this position. Spaces and signs before it are skipped.
pub fn next_word(text: &str, index: usize) -> usize {
    let mut words = text[index..].unicode_word_indices();
    let next = words.next().map(|(start, word)| index + start + word.len());
    next.unwrap_or(text.len())
}

pub fn previous_word(text: &str, index: usize) -> usize {
    let mut words = text[..index].unicode_word_indices();
    words.next_back().map_or(0, |(start, _)| start)
}

/// The word, the spaces or the sign at this position.
pub fn word_at(text: &str, index: usize) -> Range<usize> {
    let parts = text.split_word_bound_indices();
    let part = parts.take_while(|(start, _)| *start <= index).last();
    part.map_or(0..0, |(start, word)| start..start + word.len())
}

impl TextLayout {
    /// The line with the caret. At the border of two lines, it is the lower one.
    pub fn line_at(&self, index: usize) -> usize {
        let before = self
            .lines
            .iter()
            .rposition(|line| line.range.start <= index);
        before.unwrap_or(0)
    }

    /// The caret in front of this byte, as a rectangle without a width.
    pub fn caret(&self, text: &str, index: usize) -> Rect {
        let Some(line) = self.lines.get(self.line_at(index)) else {
            return Rect::ZERO;
        };
        let x = line.x(text, index);
        Rect::new(x, line.rect.y0, x, line.rect.y1)
    }

    /// The position closest to a point.
    pub fn index_at(&self, text: &str, point: Point) -> usize {
        let last = self.lines.len().saturating_sub(1);
        let below = self.lines.iter().position(|line| point.y < line.rect.y1);
        let index = below.unwrap_or(last);
        let Some(line) = self.lines.get(index) else {
            return 0;
        };
        let end = self.line_end(text, index);
        let mut best = (f64::INFINITY, line.range.start);
        let mut position = line.range.start;
        loop {
            let distance = (line.x(text, position) - point.x).abs();
            if distance < best.0 {
                best = (distance, position);
            }
            if position >= end {
                return best.1;
            }
            position = next(text, position);
        }
    }

    /// The last position that is shown in a line. A line that is wrapped ends where the
    /// next one starts, and the caret for that position is already there.
    pub fn line_end(&self, text: &str, line: usize) -> usize {
        let end = self.lines[line].range.end;
        match self.lines.get(line + 1) {
            Some(below) if below.range.start == end => {
                previous(text, end).max(self.lines[line].range.start)
            }
            _ => end,
        }
    }

    /// One rectangle for each line that the range touches.
    pub fn selection(&self, text: &str, range: Range<usize>) -> Vec<Rect> {
        let mut rects = vec![];
        for line in &self.lines {
            let start = range.start.max(line.range.start);
            let end = range.end.min(line.range.end);
            let has_break = (range.start..range.end).contains(&line.range.end);
            if start > end || (start == end && !has_break) {
                continue;
            }
            let (from, to) = (line.x(text, start), line.x(text, end));
            let mut rect = Rect::new(from.min(to), line.rect.y0, from.max(to), line.rect.y1);
            if has_break && text[line.range.end..].starts_with('\n') {
                // Otherwise, an empty line in the selection would be invisible.
                rect.x1 += line.rect.height() / 4.0;
            }
            rects.push(rect);
        }
        rects
    }
}

impl Line {
    fn x(&self, text: &str, index: usize) -> f64 {
        let inside = |cluster: &&Cluster| cluster.range.contains(&index);
        if let Some(cluster) = self.clusters.iter().find(inside) {
            // Some glyphs show several characters. Each gets the same part of the width.
            let count = |range: Range<usize>| text[range].graphemes(true).count() as f64;
            let part = count(cluster.range.start..index) / count(cluster.range.clone()).max(1.0);
            let part = if cluster.backward { 1.0 - part } else { part };
            return cluster.left + part * (cluster.right - cluster.left);
        }
        // Behind everything that has a glyph.
        let last = self.clusters.iter().max_by_key(|cluster| cluster.range.end);
        match last {
            Some(last) if index >= last.range.end && last.backward => last.left,
            Some(last) if index >= last.range.end => last.right,
            _ => self.rect.x0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fonts;
    use draftnook_doc::kurbo::Size;
    use draftnook_doc::{TextContent, TextSizing};

    /// All positions from the start to the end.
    fn walk(text: &str, step: impl Fn(&str, usize) -> usize) -> Vec<usize> {
        let mut positions = vec![0];
        while let Some(index) = positions
            .last()
            .copied()
            .filter(|index| *index < text.len())
        {
            positions.push(step(text, index));
        }
        positions
    }

    #[test]
    fn moves_by_what_people_see_as_one_character() {
        // The "e" and its accent are two characters, and the family is seven.
        let text = "ße\u{301}👨‍👩‍👧‍👦!";
        let positions = walk(text, next);
        assert_eq!(positions, [0, 2, 5, 30, 31]);
        for pair in positions.windows(2) {
            assert_eq!(previous(text, pair[1]), pair[0]);
        }
        assert_eq!((previous(text, 0), next(text, 31)), (0, 31));
    }

    #[test]
    fn moves_by_words() {
        let text = "Größe ändern, bitte.";
        let words: Vec<_> = walk(text, next_word);
        let ends: Vec<_> = words.iter().map(|index| &text[..*index]).collect();
        assert_eq!(
            ends,
            ["", "Größe", "Größe ändern", "Größe ändern, bitte", text]
        );
        assert_eq!(&text[previous_word(text, text.len())..], "bitte.");
        assert_eq!(previous_word(text, 4), 0);
        assert_eq!(&text[word_at(text, 9)], "ändern");
        assert_eq!(word_at("", 0), 0..0);
    }

    fn wrapped() -> (TextContent, std::sync::Arc<TextLayout>) {
        let mut content = TextContent::new("Größe ändern: Über uns\n\nEnde");
        content.sizing = TextSizing::AutoHeight;
        let layout = Fonts::new().layout(&content, Size::new(120.0, 0.0));
        (content, layout)
    }

    #[test]
    fn every_position_can_be_clicked() {
        let (content, layout) = wrapped();
        let text = &content.text;
        for index in walk(text, next) {
            let caret = layout.caret(text, index);
            assert_eq!(layout.index_at(text, caret.center()), index);
        }
        // Far outside, the closest line and side count.
        assert_eq!(layout.index_at(text, Point::new(-99.0, -99.0)), 0);
        assert_eq!(layout.index_at(text, Point::new(999.0, 999.0)), text.len());
        let first_end = layout.index_at(text, Point::new(999.0, 0.0));
        assert_eq!(&text[..first_end], "Größe ändern:");
    }

    #[test]
    fn a_selection_has_one_rectangle_for_each_line() {
        let (content, layout) = wrapped();
        let text = &content.text;
        let all = layout.selection(text, 0..text.len());
        assert_eq!(all.len(), layout.lines.len());
        assert!(all.iter().all(|rect| rect.width() > 0.0), "{all:?}");
        assert_eq!(layout.selection(text, 3..3), []);
        let one = layout.selection(text, 0..1);
        assert_eq!((one.len(), one[0].x0), (1, 0.0));
    }
}
