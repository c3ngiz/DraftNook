//! Finds the edges and centers of other layers near the one that is being dragged. Only
//! numbers go in and come out, so all of this can be tested without a mouse.

use draftnook_doc::kurbo::{Line, Point, Rect, Vec2};

/// What is being dragged, on the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Moving {
    pub bounds: Rect,
    /// The positions that can snap: three when moving, and one when resizing.
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snap {
    /// How far to move in addition.
    pub offset: Vec2,
    /// Where edges or centers are in line.
    pub guides: Vec<Line>,
    /// Gaps between layers that have the same size.
    pub gaps: Vec<Line>,
}

impl Moving {
    pub fn point(point: Point) -> Self {
        Self {
            bounds: Rect::from_points(point, point),
            x: vec![point.x],
            y: vec![point.y],
        }
    }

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
/// `edges` are horizontal and vertical places without a layer.
pub(crate) fn snap(moving: &Moving, others: &[Rect], edges: &[Vec<f64>; 2], reach: f64) -> Snap {
    let x = others.iter().flat_map(|other| lines(other.x0, other.x1));
    let y = others.iter().flat_map(|other| lines(other.y0, other.y1));
    let (x, y) = (x.chain(edges[0].clone()), y.chain(edges[1].clone()));
    // Only an entire layer has gaps beside it. The code for them only knows rows, and a
    // column is a row on its side.
    let (in_row, in_column) = (moving.x.len() == 3, moving.y.len() == 3);
    let turned: Vec<_> = others.iter().map(|other| turn(*other)).collect();
    let mut x: Vec<_> = offsets(&moving.x, x).collect();
    let mut y: Vec<_> = offsets(&moving.y, y).collect();
    if in_row {
        x.extend(gap_offsets(moving.bounds, others));
    }
    if in_column {
        y.extend(gap_offsets(turn(moving.bounds), &turned));
    }
    let offset = Vec2::new(nearest(&x, reach), nearest(&y, reach));
    let bounds = moving.bounds + offset;
    let mut gaps = vec![];
    if in_row {
        gaps = equal_gaps(bounds, others);
    }
    if in_column {
        let lines = equal_gaps(turn(bounds), &turned).into_iter();
        gaps.extend(lines.map(|line| {
            let turn = |point: Point| Point::new(point.y, point.x);
            Line::new(turn(line.p0), turn(line.p1))
        }));
    }
    Snap {
        offset,
        guides: guides(moving, offset, others),
        gaps,
    }
}

/// All ways from one of the positions to one of the targets.
fn offsets(moving: &[f64], targets: impl Iterator<Item = f64>) -> impl Iterator<Item = f64> {
    targets.flat_map(|target| moving.iter().map(move |from| target - from))
}

fn nearest(offsets: &[f64], reach: f64) -> f64 {
    let near = offsets
        .iter()
        .copied()
        .filter(|offset| offset.abs() <= reach);
    let nearest = near.min_by(|a, b| a.abs().total_cmp(&b.abs()));
    nearest.unwrap_or(0.0)
}

/// Swaps X and Y.
fn turn(rect: Rect) -> Rect {
    Rect::new(rect.y0, rect.x0, rect.y1, rect.x1)
}

/// The layers at the same height, from left to right. A layer around the dragged one is
/// not beside it.
fn row(moving: Rect, others: &[Rect]) -> Vec<Rect> {
    let is_beside = |other: &&Rect| {
        other.y0 < moving.y1 && moving.y0 < other.y1 && !other.contains(moving.center())
    };
    let mut row: Vec<_> = others.iter().filter(is_beside).copied().collect();
    row.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    row
}

/// The free space between two layers. `None` if they touch or overlap.
fn gap(left: Rect, right: Rect) -> Option<Line> {
    let y = f64::midpoint(left.y0.max(right.y0), left.y1.min(right.y1));
    (left.x1 < right.x0).then(|| Line::new((left.x1, y), (right.x0, y)))
}

fn width(gap: &Line) -> f64 {
    gap.p1.x - gap.p0.x
}

fn gaps(row: &[Rect]) -> Vec<Line> {
    row.windows(2)
        .filter_map(|pair| gap(pair[0], pair[1]))
        .collect()
}

/// The layers directly on the left and on the right.
fn neighbors(moving: Rect, row: &[Rect]) -> (Option<Rect>, Option<Rect>) {
    let center = moving.center().x;
    let left = row.iter().filter(|other| other.x1 <= center);
    let right = row.iter().filter(|other| other.x0 >= center);
    (
        left.max_by(|a, b| a.x1.total_cmp(&b.x1)).copied(),
        right.min_by(|a, b| a.x0.total_cmp(&b.x0)).copied(),
    )
}

/// All ways to a place where the gap to a neighbor is as large as another gap in the row.
fn gap_offsets(moving: Rect, others: &[Rect]) -> Vec<f64> {
    let row = row(moving, others);
    let (left, right) = neighbors(moving, &row);
    let mut found = vec![];
    for width in gaps(&row).iter().map(width) {
        found.extend(left.map(|left| left.x1 + width - moving.x0));
        found.extend(right.map(|right| right.x0 - width - moving.x1));
    }
    if let (Some(left), Some(right)) = (left, right) {
        found.push(f64::midpoint(left.x1, right.x0) - moving.center().x);
    }
    found
}

/// The gaps next to the dragged layer that have an equal one in the row, and those.
fn equal_gaps(moving: Rect, others: &[Rect]) -> Vec<Line> {
    let row = row(moving, others);
    let (left, right) = neighbors(moving, &row);
    let beside = [
        left.and_then(|left| gap(left, moving)),
        right.and_then(|right| gap(moving, right)),
    ];
    let is_free = |gap: &Line| gap.p1.x <= moving.x0 || gap.p0.x >= moving.x1;
    let mut all = gaps(&row);
    all.retain(is_free);
    all.extend(beside.into_iter().flatten());
    let same = |a: &Line, b: &Line| (width(a) - width(b)).abs() < 1e-6;
    let is_shown = |gap: &Line| {
        let is_equal = |own: &Line| same(gap, own);
        let is_beside = beside.iter().flatten().any(is_equal);
        is_beside && all.iter().filter(|other| same(gap, other)).count() > 1
    };
    all.iter().filter(|gap| is_shown(gap)).copied().collect()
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

    const NO_EDGES: [Vec<f64>; 2] = [vec![], vec![]];

    #[test]
    fn the_nearest_line_wins_separately_for_x_and_y() {
        let others = [
            Rect::new(0.0, 0.0, 100.0, 40.0),
            Rect::new(300.0, 200.0, 303.0, 300.0),
        ];
        // The left edge is 4 away from the right edge of the first one, and the right
        // edge is 2 away from the second one. The top is 5 below the bottom.
        let moving = Moving::all(Rect::new(104.0, 45.0, 298.0, 81.0));
        let result = snap(&moving, &others, &NO_EDGES, 6.0);
        assert_eq!(result.offset, Vec2::new(2.0, -5.0));
        assert_eq!(
            result.guides,
            [
                Line::new((300.0, 40.0), (300.0, 300.0)),
                Line::new((0.0, 40.0), (300.0, 40.0)),
            ]
        );
        let too_far = snap(&moving, &others, &NO_EDGES, 1.0);
        assert_eq!(too_far, Snap::default());
    }

    #[test]
    fn a_row_offers_the_same_gap_before_between_and_after() {
        let card = |x: f64| Rect::new(x, 0.0, x + 50.0, 80.0);
        // Three cards with a gap of 20 between the first two, and a hole of 130.
        let others = [card(0.0), card(70.0), card(250.0)];
        let snapped = |x: f64| {
            let moving = Moving {
                bounds: Rect::new(x, 30.0, x + 30.0, 40.0),
                x: vec![x; 3],
                y: vec![],
            };
            let result = snap(&moving, &others, &NO_EDGES, 4.0);
            let gaps: Vec<_> = result.gaps.iter().map(|gap| (gap.p0.x, gap.p1.x)).collect();
            (x + result.offset.x, gaps)
        };
        let (first, between) = ((50.0, 70.0), (120.0, 140.0));
        assert_eq!(snapped(-53.0), (-50.0, vec![first, (-20.0, 0.0)]));
        assert_eq!(snapped(143.0), (140.0, vec![first, between]));
        let middle = vec![(120.0, 170.0), (200.0, 250.0)];
        assert_eq!(snapped(168.0), (170.0, middle));
        assert_eq!(snapped(322.0), (320.0, vec![first, (300.0, 320.0)]));
        assert_eq!(snapped(155.0), (155.0, vec![]));
    }

    #[test]
    fn columns_work_like_rows() {
        let card = |y: f64| Rect::new(0.0, y, 80.0, y + 50.0);
        let moving = Moving::all(Rect::new(200.0, 142.0, 230.0, 192.0));
        let others = [card(0.0), card(70.0)];
        assert_eq!(snap(&moving, &others, &NO_EDGES, 4.0).gaps, []);
        let moving = Moving::all(Rect::new(12.0, 142.0, 41.0, 199.0));
        let result = snap(&moving, &others, &NO_EDGES, 4.0);
        assert_eq!(result.offset.y, -2.0);
        assert_eq!(result.gaps.len(), 2);
        assert_eq!(
            result.gaps[1],
            Line::new(
                (26.5 + result.offset.x, 120.0),
                (26.5 + result.offset.x, 140.0)
            )
        );
    }

    #[test]
    fn centers_meet_and_a_single_edge_leaves_the_others_alone() {
        let others = [Rect::new(0.0, 0.0, 100.0, 100.0)];
        let mut moving = Moving::all(Rect::new(31.0, 200.0, 71.0, 220.0));
        assert_eq!(
            snap(&moving, &others, &NO_EDGES, 6.0).offset,
            Vec2::new(-1.0, 0.0)
        );
        moving.x = vec![97.0];
        moving.y = vec![];
        let result = snap(&moving, &others, &NO_EDGES, 6.0);
        assert_eq!(result.offset, Vec2::new(3.0, 0.0));
        assert_eq!(result.guides.len(), 1);
    }
}
