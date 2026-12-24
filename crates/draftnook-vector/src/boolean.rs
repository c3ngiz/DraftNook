//! Combines shapes: union, subtract, intersect and exclude.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::catch_unwind;

use draftnook_doc::kurbo::{BezPath, PathEl};
use draftnook_doc::{BooleanOperation, FillRule};
use linesweeper::BinaryOp;

/// How many results are kept. More only happen with files that are far larger than usual.
const MAX_RESULTS: usize = 1000;

thread_local! {
    /// The scene is built again after every change, but most shapes stay the same.
    static RESULTS: RefCell<HashMap<u64, Option<BezPath>>> = RefCell::default();
}

/// Combines shapes into one, for the non-zero fill rule. The first one is at the back.
/// Returns `None` if this fails.
pub fn combine(operation: BooleanOperation, parts: &[(BezPath, FillRule)]) -> Option<BezPath> {
    let key = key(operation, parts);
    if let Some(known) = RESULTS.with_borrow(|results| results.get(&key).cloned()) {
        return known;
    }
    let result = calculate(operation, parts);
    RESULTS.with_borrow_mut(|results| {
        if results.len() >= MAX_RESULTS {
            results.clear();
        }
        results.insert(key, result.clone());
    });
    result
}

fn key(operation: BooleanOperation, parts: &[(BezPath, FillRule)]) -> u64 {
    let mut hasher = DefaultHasher::new();
    operation.hash(&mut hasher);
    for (path, fill_rule) in parts {
        (*fill_rule == FillRule::EvenOdd, path.elements().len()).hash(&mut hasher);
        for element in path {
            let (kind, points) = match element {
                PathEl::MoveTo(end) => (0, vec![end]),
                PathEl::LineTo(end) => (1, vec![end]),
                PathEl::QuadTo(a, end) => (2, vec![a, end]),
                PathEl::CurveTo(a, b, end) => (3, vec![a, b, end]),
                PathEl::ClosePath => (4, vec![]),
            };
            kind.hash(&mut hasher);
            for point in points {
                (point.x.to_bits(), point.y.to_bits()).hash(&mut hasher);
            }
        }
    }
    hasher.finish()
}

fn calculate(operation: BooleanOperation, parts: &[(BezPath, FillRule)]) -> Option<BezPath> {
    let operation = match operation {
        BooleanOperation::Union => BinaryOp::Union,
        BooleanOperation::Subtract => BinaryOp::Difference,
        BooleanOperation::Intersect => BinaryOp::Intersection,
        BooleanOperation::Exclude => BinaryOp::Xor,
    };
    let mut parts = parts.iter();
    let Some((first, fill_rule)) = parts.next() else {
        return Some(BezPath::new());
    };
    // Also a single shape can cross itself.
    let mut result = pair(first, &BezPath::new(), *fill_rule, BinaryOp::Union)?;
    for (part, fill_rule) in parts {
        let part = match fill_rule {
            FillRule::NonZero => part.clone(),
            FillRule::EvenOdd => pair(part, &BezPath::new(), *fill_rule, BinaryOp::Union)?,
        };
        result = pair(&result, &part, FillRule::NonZero, operation)?;
    }
    Some(result)
}

fn pair(
    first: &BezPath,
    second: &BezPath,
    fill_rule: FillRule,
    operation: BinaryOp,
) -> Option<BezPath> {
    let fill_rule = match fill_rule {
        FillRule::NonZero => linesweeper::FillRule::NonZero,
        FillRule::EvenOdd => linesweeper::FillRule::EvenOdd,
    };
    // The crate is young, and a rare shape must not end the app.
    let (first, second) = (closed(first), closed(second));
    let result = catch_unwind(|| linesweeper::binary_op(&first, &second, fill_rule, operation));
    let contours = result.ok()?.ok()?.into_contours();
    Some(contours.flat_map(|contour| contour.path).collect())
}

/// Connects the end of every part with its start, as filling does it.
pub fn closed(path: &BezPath) -> BezPath {
    let mut closed = BezPath::new();
    let mut is_open = false;
    for element in path {
        if is_open && matches!(element, PathEl::MoveTo(_)) {
            closed.close_path();
        }
        is_open = element != PathEl::ClosePath;
        closed.push(element);
    }
    if is_open {
        closed.close_path();
    }
    closed
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{Rect, Shape};

    #[test]
    fn four_operations() {
        // Two squares of 10 x 10 that share a quarter, and a third one in this quarter.
        let square = |at: f64, size: f64| {
            let path = Rect::new(at, at, at + size, at + size).to_path(0.1);
            (path, FillRule::NonZero)
        };
        let two = [square(0.0, 10.0), square(5.0, 10.0)];
        let three = [square(0.0, 10.0), square(5.0, 10.0), square(6.0, 2.0)];
        for (operation, area, with_third) in [
            (BooleanOperation::Union, 175.0, 175.0),
            (BooleanOperation::Subtract, 75.0, 75.0),
            (BooleanOperation::Intersect, 25.0, 4.0),
            (BooleanOperation::Exclude, 150.0, 154.0),
        ] {
            for (parts, area) in [(&two[..], area), (&three[..], with_third)] {
                // The second time, the result is only looked up.
                for _ in 0..2 {
                    let result = combine(operation, parts).unwrap();
                    assert!((result.area().abs() - area).abs() < 1e-3, "{operation:?}");
                }
            }
        }
    }

    #[test]
    fn the_fill_rule_of_each_part_counts() {
        let path = BezPath::from_svg("M0 0H30V30H0ZM10 10H20V20H10Z").unwrap();
        for (fill_rule, area) in [(FillRule::NonZero, 900.0), (FillRule::EvenOdd, 800.0)] {
            for parts in [
                vec![(path.clone(), fill_rule)],
                vec![
                    (BezPath::new(), FillRule::NonZero),
                    (path.clone(), fill_rule),
                ],
            ] {
                let result = combine(BooleanOperation::Union, &parts).unwrap();
                assert!((result.area().abs() - area).abs() < 1e-3);
            }
        }
        let mut broken = path;
        broken.line_to((0.0, f64::NAN));
        let parts = [(broken, FillRule::NonZero)];
        assert_eq!(combine(BooleanOperation::Union, &parts), None);
    }
}
