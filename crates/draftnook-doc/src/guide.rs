//! Lines in a frame that help to place layers. They are never exported.

use kurbo::Size;
use serde::{Deserialize, Serialize};

use crate::node::is_length;

/// More columns would only be a gray area.
pub const MAX_GUIDE_TRACKS: u16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LayoutGuide {
    pub kind: GuideKind,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GuideKind {
    Columns(GuideTracks),
    Rows(GuideTracks),
    /// Squares of this size.
    Grid(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GuideTracks {
    pub count: u16,
    /// Of one column, or the height of a row. Without it, all of them share the space.
    pub width: Option<f64>,
    /// Between the border of the frame and the first one. Without a width, also after the
    /// last one.
    pub margin: f64,
    pub gap: f64,
}

impl GuideTracks {
    /// Four columns, like on most phones.
    pub const NEW: Self = Self {
        count: 4,
        width: None,
        margin: 16.0,
        gap: 16.0,
    };

    /// Where each one starts and ends, in a frame of this length.
    pub fn spans(&self, length: f64) -> Vec<(f64, f64)> {
        let count = f64::from(self.count);
        let free = length - 2.0 * self.margin - (count - 1.0) * self.gap;
        let width = self.width.unwrap_or(free / count);
        // There can be more gaps than space.
        if width <= 0.0 {
            return vec![];
        }
        let start = |index| self.margin + f64::from(index) * (width + self.gap);
        (0..self.count)
            .map(|index| (start(index), start(index) + width))
            .collect()
    }
}

impl LayoutGuide {
    pub const NEW: Self = Self {
        kind: GuideKind::Columns(GuideTracks::NEW),
        visible: true,
    };

    /// All places where a layer could start or end: horizontal ones, then vertical ones.
    pub fn lines(&self, size: Size) -> [Vec<f64>; 2] {
        let ends = |tracks: GuideTracks, length| {
            let spans = tracks.spans(length).into_iter();
            spans.flat_map(|(start, end)| [start, end]).collect()
        };
        match self.kind {
            GuideKind::Columns(tracks) => [ends(tracks, size.width), vec![]],
            GuideKind::Rows(tracks) => [vec![], ends(tracks, size.height)],
            GuideKind::Grid(step) => [size.width, size.height].map(|length| {
                let count = (length / step).floor() as u32;
                (1..=count).map(|index| f64::from(index) * step).collect()
            }),
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        match self.kind {
            GuideKind::Columns(tracks) | GuideKind::Rows(tracks) => {
                let lengths = [tracks.margin, tracks.gap, tracks.width.unwrap_or(1.0)];
                (1..=MAX_GUIDE_TRACKS).contains(&tracks.count) && lengths.into_iter().all(is_length)
            }
            // Much smaller squares would be too many.
            GuideKind::Grid(step) => is_length(step) && step >= 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_columns_share_a_phone() {
        let mut tracks = GuideTracks {
            count: 4,
            width: None,
            margin: 16.0,
            gap: 12.0,
        };
        // 390 - 2 * 16 - 3 * 12 = 322
        let spans = tracks.spans(390.0);
        assert_eq!(spans[0], (16.0, 96.5));
        assert_eq!(spans[3], (293.5, 374.0));
        tracks.width = Some(50.0);
        assert_eq!(tracks.spans(390.0)[3], (202.0, 252.0));
        tracks.width = None;
        assert_eq!(tracks.spans(60.0), []);
    }

    #[test]
    fn a_grid_has_lines_in_both_directions() {
        let guide = LayoutGuide {
            kind: GuideKind::Grid(8.0),
            visible: true,
        };
        let lines = guide.lines(Size::new(20.0, 8.0));
        assert_eq!(lines, [vec![8.0, 16.0], vec![8.0]]);
    }
}
