//! An auto layout with columns and rows, like the grid of CSS.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::node::is_length;

/// Enough for a calendar with a column for every day of a quarter.
pub const MAX_TRACKS: usize = 100;

/// The gap of the auto layout lies between the columns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    /// At least one.
    pub columns: Vec<Track>,
    /// Children without space create more rows, each as high as its content.
    pub rows: Vec<Track>,
    pub row_gap: f64,
}

/// The cells of a layer. Without this, it gets the next free cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridPlacement {
    /// Counts from 0.
    pub column: u16,
    pub row: u16,
    /// How many columns it covers, at least one. Beyond the last column, it has no effect.
    pub column_span: u16,
    pub row_span: u16,
}

impl GridPlacement {
    /// The same place without columns that do not exist. Rows are created instead.
    #[must_use]
    pub fn within(self, columns: usize) -> Self {
        let columns = columns.max(1) as u16;
        let column = self.column.min(columns - 1);
        Self {
            column,
            column_span: self.column_span.clamp(1, columns - column),
            ..self
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let is_valid = |start: u16, span: u16| {
            let end = usize::from(start) + usize::from(span);
            span > 0 && end <= MAX_TRACKS
        };
        is_valid(self.column, self.column_span) && is_valid(self.row, self.row_span)
    }
}

/// The size of a column or a row.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Track {
    Fixed(f64),
    /// A share of the free space. A 2 gets twice as much as a 1.
    Flexible(f64),
    /// As large as the largest child inside.
    Hug,
}

impl Grid {
    /// Two equal columns.
    pub fn new() -> Self {
        Self {
            columns: vec![Track::Flexible(1.0); 2],
            rows: vec![],
            row_gap: 0.0,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let tracks = self.columns.iter().chain(&self.rows);
        !self.columns.is_empty()
            && self.columns.len().max(self.rows.len()) <= MAX_TRACKS
            && is_length(self.row_gap)
            && tracks.copied().all(Track::is_valid)
    }
}

impl Default for Grid {
    fn default() -> Self {
        Self::new()
    }
}

impl Track {
    fn is_valid(self) -> bool {
        match self {
            Self::Fixed(size) => is_length(size),
            Self::Flexible(share) => is_length(share) && share > 0.0,
            Self::Hug => true,
        }
    }
}

/// The words of CSS: `120`, `1fr` or `auto`.
impl fmt::Display for Track {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Fixed(size) => write!(f, "{size}"),
            Self::Flexible(share) => write!(f, "{share}fr"),
            Self::Hug => f.write_str("auto"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidTrack;

impl FromStr for Track {
    type Err = InvalidTrack;

    fn from_str(text: &str) -> Result<Self, InvalidTrack> {
        let number = |text: &str| text.replace(',', ".").parse().map_err(|_| InvalidTrack);
        let text = text.trim().to_lowercase();
        let track = match text.strip_suffix("fr") {
            _ if text == "auto" => Self::Hug,
            Some("") => Self::Flexible(1.0),
            Some(share) => Self::Flexible(number(share)?),
            None => Self::Fixed(number(text.strip_suffix("px").unwrap_or(&text))?),
        };
        track.is_valid().then_some(track).ok_or(InvalidTrack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_can_be_written_and_read() {
        for (text, track, short) in [
            ("120", Track::Fixed(120.0), "120"),
            ("12,5px", Track::Fixed(12.5), "12.5"),
            ("FR", Track::Flexible(1.0), "1fr"),
            ("2fr", Track::Flexible(2.0), "2fr"),
            ("Auto", Track::Hug, "auto"),
        ] {
            assert_eq!(text.parse(), Ok(track));
            assert_eq!(track.to_string(), short);
        }
        for text in ["", "wide", "-5", "0fr", "NaN", "inffr"] {
            assert_eq!(text.parse::<Track>(), Err(InvalidTrack), "{text}");
        }
    }
}
