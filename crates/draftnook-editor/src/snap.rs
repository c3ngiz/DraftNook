//! Finds the edges and centers of other layers near the one that is being dragged. Only
//! numbers go in and come out, so all of this can be tested without a mouse.

use draftnook_doc::kurbo::{Line, Rect, Vec2};

/// What is being dragged, on the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Moving {
    pub bounds: Rect,
    /// The positions that can snap: three when moving, and one when resizing.
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Snap {
    /// How far to move in addition.
    pub offset: Vec2,
    pub guides: Vec<Line>,
}

impl Moving {
    /// All edges and centers.
    pub fn all(bounds: Rect) -> Self {
        Self {
            bounds,
            x: lines(bounds.x0, bounds.x1).to_vec(),
            y: lines(bounds.y0, bounds.y1).to_vec(),
        }
    }
}

fn lines(from: f64, to: f64) -> [f64; 3] {
    [from, f64::midpoint(from, to), to]
}

/// `reach` is the largest distance that still snaps.
pub(crate) fn snap(moving: &Moving, others: &[Rect], reach: f64) -> Snap {
    let x = others.iter().flat_map(|other| lines(other.x0, other.x1));
    let y = others.iter().flat_map(|other| lines(other.y0, other.y1));
    let offset = Vec2::new(
        nearest(&moving.x, x, reach).unwrap_or(0.0),
        nearest(&moving.y, y, reach).unwrap_or(0.0),
    );
    Snap {
        offset,
        guides: guides(moving, offset, others),
    }
}

/// The shortest way from one of the positions to one of the targets.
fn nearest(moving: &[f64], targets: impl Iterator<Item = f64>, reach: f64) -> Option<f64> {
    let offsets = targets.flat_map(|target| moving.iter().map(move |from| target - from));
    let near = offsets.filter(|offset| offset.abs() <= reach);
    near.min_by(|a, b| a.abs().total_cmp(&b.abs()))
}

/// A line for every position that now is the same as in other layers. It reaches across
/// all of them.
fn guides(moving: &Moving, offset: Vec2, others: &[Rect]) -> Vec<Line> {
    let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let bounds = moving.bounds + offset;
    let mut guides = vec![];
    for x in moving.x.iter().map(|x| x + offset.x) {
        let matching = others
            .iter()
            .filter(|other| lines(other.x0, other.x1).iter().any(|line| same(*line, x)));
        if let Some(all) = matching.copied().reduce(|all, other| all.union(other)) {
            let (from, to) = (all.y0.min(bounds.y0), all.y1.max(bounds.y1));
            guides.push(Line::new((x, from), (x, to)));
        }
    }
    for y in moving.y.iter().map(|y| y + offset.y) {
        let matching = others
            .iter()
            .filter(|other| lines(other.y0, other.y1).iter().any(|line| same(*line, y)));
        if let Some(all) = matching.copied().reduce(|all, other| all.union(other)) {
            let (from, to) = (all.x0.min(bounds.x0), all.x1.max(bounds.x1));
            guides.push(Line::new((from, y), (to, y)));
        }
    }
    guides
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_line_wins_separately_for_x_and_y() {
        let others = [
            Rect::new(0.0, 0.0, 100.0, 40.0),
            Rect::new(300.0, 200.0, 303.0, 300.0),
        ];
        // The left edge is 4 away from the right edge of the first one, and the right
        // edge is 2 away from the second one. The top is 5 below the bottom.
        let moving = Moving::all(Rect::new(104.0, 45.0, 298.0, 81.0));
        let result = snap(&moving, &others, 6.0);
        assert_eq!(result.offset, Vec2::new(2.0, -5.0));
        assert_eq!(
            result.guides,
            [
                Line::new((300.0, 40.0), (300.0, 300.0)),
                Line::new((0.0, 40.0), (300.0, 40.0)),
            ]
        );
        let too_far = snap(&moving, &others, 1.0);
        assert_eq!(too_far, Snap::default());
    }

    #[test]
    fn centers_meet_and_a_single_edge_leaves_the_others_alone() {
        let others = [Rect::new(0.0, 0.0, 100.0, 100.0)];
        let mut moving = Moving::all(Rect::new(31.0, 200.0, 71.0, 220.0));
        assert_eq!(snap(&moving, &others, 6.0).offset, Vec2::new(-1.0, 0.0));
        moving.x = vec![97.0];
        moving.y = vec![];
        let result = snap(&moving, &others, 6.0);
        assert_eq!(result.offset, Vec2::new(3.0, 0.0));
        assert_eq!(result.guides.len(), 1);
    }
}
