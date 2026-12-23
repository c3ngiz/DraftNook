//! The way of a connector: only right angles, and around the two shapes at its ends.
//!
//! All ways use the lines of a small grid, which come from the edges of both shapes. On it,
//! Dijkstra's algorithm finds the cheapest way. A bend costs as much as a long detour.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use kurbo::{Point, Rect, Vec2};

use crate::Side;

/// How far a line goes straight before its first bend, if there is enough room.
const GAP: f64 = 20.0;
/// What a bend costs, as a length.
const BEND: f64 = 200.0;
/// Edges that touch do not count as crossed.
const TINY: f64 = 1e-6;

#[derive(Debug, Clone, Copy)]
pub(crate) struct End {
    pub point: Point,
    /// Free ends have no shape.
    pub shape: Option<(Rect, Side)>,
}

/// A crossing in the grid, and the direction of the line there. A bend is a step, too.
type Step = (usize, usize, Side);

/// All corners of the line, including both ends.
pub(crate) fn route(from: End, to: End) -> Vec<Point> {
    let areas = [from, to].map(|end| end.shape.map(|(area, _)| area));
    let gap = match areas {
        // Both lines meet in the middle if there is little room between the shapes.
        [Some(a), Some(b)] if distance(a, b) > 0.0 => GAP.min(distance(a, b) / 2.0),
        _ => GAP,
    };
    let [start, stop] = [from, to].map(|end| before_bend(end, gap));
    let lines = |low: fn(Rect) -> f64, high: fn(Rect) -> f64, at: fn(Point) -> f64| {
        let areas = areas.iter().flatten();
        let mut lines: Vec<_> = areas
            .flat_map(|area| [low(*area) - gap, high(*area) + gap])
            .chain([at(start), at(stop), at(start.midpoint(stop))])
            .collect();
        lines.sort_by(f64::total_cmp);
        lines.dedup();
        lines
    };
    let grid = Grid {
        x: lines(|area| area.x0, |area| area.x1, |point| point.x),
        y: lines(|area| area.y0, |area| area.y1, |point| point.y),
        middle: start.midpoint(stop),
    };
    let sides = [from, to].map(|end| end.shape.map(|(_, side)| side));
    let walls: Vec<_> = areas.into_iter().flatten().collect();
    // Shapes that overlap can leave no way around both of them.
    let way = grid.way(start, stop, sides, &walls);
    let way = way.or_else(|| grid.way(start, stop, sides, &[]));
    let mut points = vec![from.point];
    points.extend(way.unwrap_or_default());
    points.push(to.point);
    without_needless(points)
}

/// How much room there is between two rectangles. Negative if they overlap.
fn distance(a: Rect, b: Rect) -> f64 {
    let x = (b.x0 - a.x1).max(a.x0 - b.x1);
    let y = (b.y0 - a.y1).max(a.y0 - b.y1);
    x.max(y)
}

/// Where the line may bend for the first time.
fn before_bend(end: End, gap: f64) -> Point {
    let Point { x, y } = end.point;
    match end.shape {
        None => end.point,
        Some((area, Side::Left)) => Point::new(area.x0 - gap, y),
        Some((area, Side::Right)) => Point::new(area.x1 + gap, y),
        Some((area, Side::Top)) => Point::new(x, area.y0 - gap),
        Some((area, Side::Bottom)) => Point::new(x, area.y1 + gap),
    }
}

struct Grid {
    x: Vec<f64>,
    y: Vec<f64>,
    middle: Point,
}

impl Grid {
    fn at(&self, (x, y, _): Step) -> Point {
        Point::new(self.x[x], self.y[y])
    }

    /// `None` if the walls leave no way.
    fn way(
        &self,
        start: Point,
        stop: Point,
        [first, last]: [Option<Side>; 2],
        walls: &[Rect],
    ) -> Option<Vec<Point>> {
        let place = |lines: &[f64], at: f64| lines.iter().position(|line| *line == at);
        let (x, y) = (place(&self.x, start.x)?, place(&self.y, start.y)?);
        let mut open = BinaryHeap::new();
        let mut before: BTreeMap<Step, Option<Step>> = BTreeMap::new();
        for side in Side::ALL {
            if first.is_none_or(|first| first == side) {
                open.push(Reverse((0, (x, y, side), None)));
            }
        }
        // The heap returns the cheapest step first, so the first visit is the best one.
        while let Some(Reverse((cost, step, from))) = open.pop() {
            if before.contains_key(&step) {
                continue;
            }
            before.insert(step, from);
            // It arrives in the direction that leads into the shape.
            if self.at(step) == stop && last.is_none_or(|last| step.2 == last.opposite()) {
                let mut way = vec![stop];
                let mut step = step;
                while let Some(Some(from)) = before.get(&step) {
                    way.push(self.at(*from));
                    step = *from;
                }
                way.reverse();
                return Some(way);
            }
            // Whole numbers can be ordered, unlike fractions.
            let cost_after = |length: f64| cost + (length * 1000.0) as u64;
            for side in Side::ALL {
                if side != step.2 && side != step.2.opposite() {
                    let turned = (step.0, step.1, side);
                    open.push(Reverse((cost_after(BEND), turned, Some(step))));
                }
            }
            let Some(next) = self.next(step) else {
                continue;
            };
            let (a, b) = (self.at(step), self.at(next));
            let is_blocked = |wall: &Rect| {
                let wall = wall.inset(-TINY);
                let line = Rect::from_points(a, b);
                line.x0 < wall.x1 && line.x1 > wall.x0 && line.y0 < wall.y1 && line.y1 > wall.y0
            };
            if walls.iter().any(is_blocked) {
                continue;
            }
            // Of two equal ways, the one through the middle looks better.
            let is_middle = match step.2 {
                Side::Left | Side::Right => a.y == self.middle.y,
                Side::Top | Side::Bottom => a.x == self.middle.x,
            };
            let length = a.distance(b) * if is_middle { 0.99 } else { 1.0 };
            open.push(Reverse((cost_after(length), next, Some(step))));
        }
        None
    }

    /// The next crossing in the same direction.
    fn next(&self, (x, y, side): Step) -> Option<Step> {
        let (x, y) = match side {
            Side::Left => (x.checked_sub(1)?, y),
            Side::Right => (x + 1, y),
            Side::Top => (x, y.checked_sub(1)?),
            Side::Bottom => (x, y + 1),
        };
        (x < self.x.len() && y < self.y.len()).then_some((x, y, side))
    }
}

/// Only keeps the ends and the points where the direction changes.
fn without_needless(points: Vec<Point>) -> Vec<Point> {
    let mut kept: Vec<Point> = vec![];
    for point in points {
        if kept.last() == Some(&point) {
            continue;
        }
        if let [.., a, b] = kept[..]
            && is_straight(b - a, point - b)
        {
            kept.pop();
        }
        kept.push(point);
    }
    kept
}

fn is_straight(a: Vec2, b: Vec2) -> bool {
    a.cross(b).abs() < TINY && a.dot(b) > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(area: Rect, side: Side) -> End {
        End {
            point: side.middle(area),
            shape: Some((area, side)),
        }
    }

    #[test]
    fn all_sides_can_be_connected() {
        let first = Rect::new(0.0, 0.0, 100.0, 60.0);
        for (x, y) in [
            (300.0, 200.0),
            (-300.0, 20.0),
            (0.0, 200.0),
            // Close together.
            (108.0, 0.0),
            (40.0, 62.0),
            (100.0, 0.0),
            // Overlapping.
            (50.0, 30.0),
            (0.0, 0.0),
        ] {
            let second = Rect::new(x, y, x + 100.0, y + 60.0);
            let has_room = distance(first, second) > 0.0;
            for from in Side::ALL {
                for to in Side::ALL {
                    let case = format!("{from:?} to {to:?} at {x}, {y}");
                    let points = route(end(first, from), end(second, to));
                    assert_eq!(points[0], from.middle(first), "{case}");
                    assert_eq!(points.last(), Some(&to.middle(second)), "{case}");
                    for line in points.windows(2) {
                        let (a, b) = (line[0], line[1]);
                        assert!(a.x == b.x || a.y == b.y, "{case}: {points:?}");
                        let line = Rect::from_points(a, b);
                        for area in [first, second].map(|area| area.inset(-TINY)) {
                            let is_outside = line.x1 <= area.x0
                                || line.x0 >= area.x1
                                || line.y1 <= area.y0
                                || line.y0 >= area.y1;
                            assert!(is_outside || !has_room, "{case}: {points:?}");
                        }
                    }
                    if has_room {
                        assert!(points.len() <= 6, "{case}: {points:?}");
                        assert!((points[1] - points[0]).dot(from.direction()) > 0.0);
                    }
                }
            }
        }
    }

    #[test]
    fn a_line_bends_in_the_middle() {
        let first = Rect::new(0.0, 0.0, 100.0, 60.0);
        let second = Rect::new(300.0, 200.0, 400.0, 260.0);
        let points = route(end(first, Side::Right), end(second, Side::Left));
        let expected = [(100.0, 30.0), (200.0, 30.0), (200.0, 230.0), (300.0, 230.0)];
        assert_eq!(points, expected.map(Point::from));

        let level = Rect::new(300.0, 0.0, 400.0, 60.0);
        let points = route(end(first, Side::Right), end(level, Side::Left));
        assert_eq!(points, [Point::new(100.0, 30.0), Point::new(300.0, 30.0)]);

        let free = End {
            point: Point::new(300.0, 300.0),
            shape: None,
        };
        let points = route(end(first, Side::Right), free);
        assert_eq!(points.len(), 3);
    }
}
