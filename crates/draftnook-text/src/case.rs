//! Upper and lower case for display. "ß" becomes "SS", so positions in the shown text are
//! not the same as in the document.

use std::ops::Range;

use draftnook_doc::TextCase;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) struct Shown {
    pub text: String,
    /// For each character of the document: its bytes there, and where it ends in `text`.
    /// Empty if both texts have the same positions.
    parts: Vec<(Range<usize>, usize)>,
}

/// The text with the letters that people see.
pub fn shown_text(text: &str, case: TextCase) -> String {
    Shown::new(text, case).text
}

impl Shown {
    pub fn new(text: &str, case: TextCase) -> Self {
        // Without a capital first letter, words keep the case of their other letters.
        let starts: Vec<_> = match case {
            TextCase::Original => {
                return Self {
                    text: text.to_owned(),
                    parts: vec![],
                };
            }
            TextCase::Title => text.unicode_word_indices().map(|(at, _)| at).collect(),
            TextCase::Upper | TextCase::Lower => vec![],
        };
        let mut shown = String::with_capacity(text.len());
        let mut parts = vec![];
        for (at, character) in text.char_indices() {
            match case {
                TextCase::Upper => shown.extend(character.to_uppercase()),
                TextCase::Lower => shown.extend(character.to_lowercase()),
                TextCase::Title if starts.binary_search(&at).is_ok() => {
                    shown.extend(character.to_uppercase());
                }
                _ => shown.push(character),
            }
            parts.push((at..at + character.len_utf8(), shown.len()));
        }
        Self { text: shown, parts }
    }

    /// The bytes of the document that this part shows, always whole characters.
    pub fn stored(&self, range: Range<usize>) -> Range<usize> {
        if self.parts.is_empty() {
            return range;
        }
        let part = |at: usize| {
            let index = self.parts.partition_point(|(_, end)| *end <= at);
            self.parts.get(index).map(|(stored, _)| stored.clone())
        };
        let end = self.parts.last().map_or(0, |(stored, _)| stored.end);
        let start = part(range.start).map_or(end, |stored| stored.start);
        if range.is_empty() {
            return start..start;
        }
        start..part(range.end - 1).map_or(end, |stored| stored.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_lead_back_to_the_document() {
        let shown = Shown::new("straße", TextCase::Upper);
        assert_eq!(shown.text, "STRASSE");
        // Each half of "SS" is the whole "ß".
        assert_eq!(shown.stored(5..6), 4..6);
        assert_eq!(shown.stored(6..7), 6..7);
        assert_eq!(shown.stored(0..7), 0..7);
        assert_eq!(shown.stored(7..7), 7..7);

        let lower = Shown::new("ÜBER Uns", TextCase::Lower);
        assert_eq!(lower.text, "über uns");
        let title = Shown::new("über uns, McDonald's", TextCase::Title);
        assert_eq!(title.text, "Über Uns, McDonald's");
        assert_eq!(Shown::new("", TextCase::Upper).stored(0..0), 0..0);
    }
}
