//! Charts from numbers, as normal layers.

use std::collections::BTreeMap;

use draftnook_doc::kurbo::{BezPath, Point, Rect, Shape};
use draftnook_doc::{
    Color, Constraint, Fill, FillRule, Node, NodeId, NodeKind, Op, Outline, Parent, Stroke,
    StrokePosition, Subtree,
};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::Value;

use crate::props::read_color;
use crate::queue::Design;
use crate::read::outcome;
use crate::system::is_name;
use crate::write::{commit, find_holder, index_in};

const MAX_VALUES: usize = 1000;
const LINE_WIDTH: f64 = 2.0;
/// How strong the color below the line is.
const AREA_OPACITY: f64 = 0.15;
/// The part of the space of a bar that stays free.
const BAR_GAP: f64 = 0.3;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateChart {
    kind: ChartKind,
    /// From left to right, with equal distances.
    values: Vec<f64>,
    /// The value at the bottom. Without it, a line starts at its lowest value, and the others
    /// at 0. For several lines in one chart, give all of them the same `min` and `max`.
    min: Option<f64>,
    /// The value at the top. Without it, this is the highest one.
    max: Option<f64>,
    /// Rounds a line without going above or below its values.
    #[serde(default)]
    smooth: bool,
    /// `#RRGGBB` or the ID of a color variable.
    color: String,
    width: f64,
    height: f64,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    /// Such as "Tide". The default is Chart.
    name: Option<String>,
    /// The page or the layer that gets it. Without it, this is the page that is shown.
    parent: Option<String>,
    /// After how many children of `parent` it goes. Without it, it comes last.
    index: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum ChartKind {
    Line,
    /// A line, and its color down to 0.
    Area,
    Bars,
}

pub(crate) fn create(design: &mut Design, new: &CreateChart) -> Result<Value, String> {
    let name = new.name.as_deref().unwrap_or("Chart");
    if !is_name(name) {
        return Err("name: needs 1 to 200 letters".to_owned());
    }
    let color = read_color(design.editor.document(), "color", &new.color)?;
    let color = color.ok_or("color: a chart needs one")?;
    let is_side = |side: f64| side > 0.0 && side.is_finite();
    if !is_side(new.width) || !is_side(new.height) || !new.x.is_finite() || !new.y.is_finite() {
        return Err("width and height: must be larger than 0".to_owned());
    }
    let scale = Scale::of(new)?;
    let parent = find_holder(design, new.parent.as_deref())?;
    let index = index_in(design, parent, new.index)?;
    let root = design.editor.reserve_id();
    let layers = match new.kind {
        ChartKind::Bars => bars(new, &scale, color, root),
        ChartKind::Line | ChartKind::Area => lines(new, &scale, color, root),
    };
    let area = Rect::new(new.x, new.y, new.x + new.width, new.y + new.height);
    let mut frame = Node::new(parent, name, area, NodeKind::Frame { clip: false });
    let mut nodes = BTreeMap::new();
    for mut layer in layers {
        // The chart can get another size later.
        layer.constraints = [Constraint::Scale; 2];
        let id = design.editor.reserve_id();
        frame.children.push(id);
        nodes.insert(id, layer);
    }
    nodes.insert(root, frame);
    let op = Op::Insert {
        subtree: Subtree { root, nodes },
        parent,
        index,
    };
    commit(design, vec![op], "Created a chart".to_owned(), &[root])?;
    // The single bars would only cost the agent time.
    let depth = u32::from(new.kind != ChartKind::Bars);
    Ok(outcome(design, &[root], depth))
}

struct Scale {
    min: f64,
    max: f64,
    height: f64,
}

impl Scale {
    fn of(new: &CreateChart) -> Result<Self, String> {
        let least = if new.kind == ChartKind::Bars { 1 } else { 2 };
        if !(least..=MAX_VALUES).contains(&new.values.len()) {
            return Err(format!("values: needs {least} to {MAX_VALUES} numbers"));
        }
        let from_zero = (new.kind != ChartKind::Line).then_some(0.0);
        let shown = || new.values.iter().copied().chain(from_zero);
        let lowest = shown().fold(f64::INFINITY, f64::min);
        let highest = shown().fold(f64::NEG_INFINITY, f64::max);
        let (min, mut max) = (new.min.unwrap_or(lowest), new.max.unwrap_or(highest));
        let outside = |value: &f64| !(min..=max).contains(value);
        if !(max - min).is_finite() || new.values.iter().any(outside) {
            return Err("min and max: all values must lie between them".to_owned());
        }
        // Equal values would be divided by zero.
        if min == max {
            max = min + 1.0;
        }
        let height = new.height;
        Ok(Self { min, max, height })
    }

    fn y(&self, value: f64) -> f64 {
        self.height * (1.0 - (value - self.min) / (self.max - self.min))
    }

    /// Where bars and areas begin. That is 0, if the chart shows it.
    fn base(&self) -> f64 {
        self.y(0.0_f64.clamp(self.min, self.max))
    }
}

fn bars(new: &CreateChart, scale: &Scale, color: Color, root: NodeId) -> Vec<Node> {
    let mut left = 0.0;
    let count = new.values.len();
    // The gaps are only between the bars.
    let space = new.width / (count as f64 - BAR_GAP);
    let bars = new.values.iter().map(|value| {
        let (y, base) = (scale.y(*value), scale.base());
        let rect = Rect::new(left, y, left + space * (1.0 - BAR_GAP), base).abs();
        left += space;
        Node::rectangle(Parent::Node(root), format!("Bar {value}"), rect, color)
    });
    bars.collect()
}

fn lines(new: &CreateChart, scale: &Scale, color: Color, root: NodeId) -> Vec<Node> {
    let step = new.width / (new.values.len() - 1) as f64;
    let values = new.values.iter().enumerate();
    let points: Vec<_> = values
        .map(|(index, value)| Point::new(index as f64 * step, scale.y(*value)))
        .collect();
    let line = curve(&points, new.smooth);
    let mut layers = vec![];
    if new.kind == ChartKind::Area {
        let mut area = line.clone();
        area.line_to((new.width, scale.base()));
        area.line_to((0.0, scale.base()));
        area.close_path();
        layers.push(Node {
            fills: vec![Fill::solid(color)],
            opacity: AREA_OPACITY,
            ..path(root, "Area", area)
        });
    }
    let stroke = Stroke {
        position: StrokePosition::Center,
        ..Stroke::border(color, LINE_WIDTH)
    };
    layers.push(Node {
        strokes: vec![stroke],
        ..path(root, "Line", line)
    });
    layers
}

fn path(root: NodeId, name: &str, mut path: BezPath) -> Node {
    let area = path.bounding_box();
    path.apply_affine(draftnook_doc::kurbo::Affine::translate(
        -area.origin().to_vec2(),
    ));
    let outline = Outline {
        path,
        size: area.size(),
        fill_rule: FillRule::NonZero,
    };
    Node::new(Parent::Node(root), name, area, NodeKind::Path(outline))
}

/// A line through all points. The smooth one follows the method of Fritsch and Carlson: at a
/// highest or lowest point it is flat, so it never shows values that do not exist.
fn curve(points: &[Point], is_smooth: bool) -> BezPath {
    let slopes: Vec<_> = points
        .windows(2)
        .map(|pair| (pair[1].y - pair[0].y) / (pair[1].x - pair[0].x))
        .collect();
    let slope_at = |index: usize| {
        let before = index.checked_sub(1).map(|index| slopes[index]);
        match (before, slopes.get(index).copied()) {
            (Some(a), Some(b)) if a * b <= 0.0 => 0.0,
            (Some(a), Some(b)) => 2.0 * a * b / (a + b),
            (Some(slope), None) | (None, Some(slope)) => slope,
            (None, None) => 0.0,
        }
    };
    let mut path = BezPath::new();
    path.move_to(points[0]);
    for (index, pair) in points.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        if !is_smooth {
            path.line_to(to);
            continue;
        }
        let third = (to.x - from.x) / 3.0;
        path.curve_to(
            (from.x + third, from.y + third * slope_at(index)),
            (to.x - third, to.y - third * slope_at(index + 1)),
            to.into(),
        );
    }
    path
}
