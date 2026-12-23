//! Tests the crate for boolean operations with real icons. This is the evidence for the
//! choice in docs/milestones/milestone_20.md.

#![allow(clippy::unwrap_used)]

use std::panic::catch_unwind;
use std::time::{Duration, Instant};

use draftnook_doc::kurbo::{Affine, BezPath, Circle, PathEl, Point, Rect, Shape};
use linesweeper::{BinaryOp, FillRule, binary_op};
use swash::scale::ScaleContext;
use swash::zeno::{Command, PathData};

const OPERATIONS: [BinaryOp; 4] = [
    BinaryOp::Union,
    BinaryOp::Difference,
    BinaryOp::Intersection,
    BinaryOp::Xor,
];
/// Points in a row and in a column at which a result is checked.
const POINTS: usize = 150;

#[derive(Default)]
struct Summary {
    results: usize,
    failed: usize,
    /// The largest part of the points that is on the wrong side.
    wrong: f64,
    curves: usize,
    time: Duration,
    longest: Duration,
}

impl Summary {
    fn print(&self, name: &str) {
        println!(
            "{name:14} {} results, {} failed, at most {:.3}% wrong, {} curves on average, \
             {:.2} ms on average, {:.2} ms at most",
            self.results,
            self.failed,
            self.wrong * 100.0,
            self.curves / (self.results - self.failed).max(1),
            self.time.as_secs_f64() * 1000.0 / self.results as f64,
            self.longest.as_secs_f64() * 1000.0,
        );
    }
}

fn main() {
    let icons = icons(61);
    let icon_pairs: Vec<_> = icons
        .windows(2)
        .map(|pair| (pair[0].clone(), Affine::translate((3.1, 2.3)) * &pair[1]))
        .collect();
    let rect = |x: f64, y: f64, size: f64| Rect::new(x, y, x + size, y + size).to_path(0.1);
    let circle = |x: f64, radius: f64| Circle::new((x, 50.0), radius).to_path(1e-4);
    let star = BezPath::from_svg("M50 0L79 90L2 35L98 35L21 90Z").unwrap();
    let special = [
        // Touching edges, and only a part of an edge.
        (rect(0.0, 0.0, 50.0), rect(50.0, 0.0, 50.0)),
        (rect(0.0, 0.0, 50.0), rect(50.0, 25.0, 50.0)),
        // Equal shapes, and one inside the other with a common edge.
        (rect(0.0, 0.0, 50.0), rect(0.0, 0.0, 50.0)),
        (circle(50.0, 40.0), circle(50.0, 40.0)),
        (rect(0.0, 0.0, 50.0), rect(10.0, 0.0, 20.0)),
        // Circles that touch in one point, from outside and from inside.
        (circle(30.0, 20.0), circle(70.0, 20.0)),
        (circle(50.0, 40.0), circle(70.0, 20.0)),
        // A star that crosses itself.
        (star.clone(), circle(50.0, 30.0)),
        (star.clone(), star),
        // Nothing in common, a hole, and an empty shape.
        (rect(0.0, 0.0, 20.0), rect(60.0, 60.0, 20.0)),
        (rect(0.0, 0.0, 90.0), circle(50.0, 20.0)),
        (rect(0.0, 0.0, 20.0), BezPath::new()),
    ];
    for (name, pairs) in [("icons", icon_pairs), ("special cases", special.to_vec())] {
        compare(name, &pairs);
    }
}

fn compare(name: &str, pairs: &[(BezPath, BezPath)]) {
    let mut summary = Summary::default();
    for (index, (first, second)) in pairs.iter().enumerate() {
        for operation in OPERATIONS {
            let start = Instant::now();
            let result = catch_unwind(|| binary_op(first, second, FillRule::NonZero, operation));
            let time = start.elapsed();
            summary.results += 1;
            summary.time += time;
            summary.longest = summary.longest.max(time);
            let Ok(Ok(result)) = result else {
                println!("{name} {index}: {operation:?} failed");
                summary.failed += 1;
                continue;
            };
            let result: BezPath = result.into_contours().flat_map(|part| part.path).collect();
            let wrong = wrong(first, second, operation, &result);
            if wrong > 0.001 {
                println!("{name} {index}: {operation:?}, {:.2}% wrong", wrong * 100.0);
            }
            summary.wrong = summary.wrong.max(wrong);
            summary.curves += result.segments().count();
        }
    }
    summary.print(name);
}

/// Which part of many points is inside where it should be outside, or the other way.
fn wrong(first: &BezPath, second: &BezPath, operation: BinaryOp, result: &BezPath) -> f64 {
    let area = first.bounding_box().union(second.bounding_box());
    let mut wrong = 0;
    for index in 0..POINTS * POINTS {
        let at = |step: usize, size: f64| (step as f64 + 0.4871) / POINTS as f64 * size;
        let x = area.x0 + at(index % POINTS, area.width());
        let y = area.y0 + at(index / POINTS, area.height());
        let is_in = |path: &BezPath| path.winding(Point::new(x, y)) != 0;
        let (a, b) = (is_in(first), is_in(second));
        let expected = match operation {
            BinaryOp::Union => a || b,
            BinaryOp::Difference => a && !b,
            BinaryOp::Intersection => a && b,
            BinaryOp::Xor => a != b,
        };
        wrong += usize::from(expected != is_in(result));
    }
    wrong as f64 / (POINTS * POINTS) as f64
}

/// The shapes of the first icons in the font of Lucide.
fn icons(count: usize) -> Vec<BezPath> {
    let font = swash::FontRef::from_index(lucide_icons::LUCIDE_FONT_BYTES, 0).unwrap();
    let mut context = ScaleContext::new();
    let mut scaler = context.builder(font).size(24.0).build();
    let outlines = (1..).filter_map(|glyph| scaler.scale_outline(glyph));
    let paths = outlines.map(|outline| {
        let point = |at: swash::zeno::Vector| Point::new(at.x.into(), at.y.into());
        let elements = outline.path().commands().map(|command| match command {
            Command::MoveTo(end) => PathEl::MoveTo(point(end)),
            Command::LineTo(end) => PathEl::LineTo(point(end)),
            Command::QuadTo(a, end) => PathEl::QuadTo(point(a), point(end)),
            Command::CurveTo(a, b, end) => PathEl::CurveTo(point(a), point(b), point(end)),
            Command::Close => PathEl::ClosePath,
        });
        elements.collect::<BezPath>()
    });
    let paths = paths.filter(|path| !path.elements().is_empty());
    paths.take(count).collect()
}
