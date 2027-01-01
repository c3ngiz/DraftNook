//! Writes styles in the words of CSS.

use std::fmt::{self, Write};

use draftnook_doc::kurbo::{Point, Size, Vec2};
use draftnook_doc::{
    Align, AutoLayout, BindTarget, BlendMode, Color, Direction, EffectKind, Fill, Gap, Glass,
    Gradient, GradientKind, Node, NodeKind, Sizing, StrokePosition, TextAlign, TextCase,
    TextContent, TextSizing, Track, VerticalAlign,
};

use super::model::{Content, Element, Model, Number, hex, value_text};
use super::{kebab, number};

/// Properties with their values, in the order of a careful person: place, layout, look, text.
pub(crate) type Style = Vec<(&'static str, String)>;

/// Not a property, but the start of one. The value is the rest of its name with its value.
pub(crate) const VARIABLE: &str = "--";

/// Styles with names, for one element and everything inside of it.
#[derive(Default)]
pub(crate) struct Sheet {
    /// The variables, as text.
    variables: String,
    rules: Vec<Rule>,
}

struct Rule {
    /// Without a number.
    base: String,
    name: String,
    style: Style,
    comments: Vec<String>,
}

/// Nothing but the variables.
pub(crate) fn variables(model: &Model) -> Sheet {
    let mut sheet = Sheet::default();
    for (name, value) in model.variables.values() {
        let _ = writeln!(sheet.variables, "  --{name}: {};", value_text(value));
    }
    sheet
}

pub(crate) fn sheet(model: &Model) -> Sheet {
    let mut sheet = variables(model);
    add_all(&mut sheet, model, &model.root, None);
    sheet
}

fn add_all(sheet: &mut Sheet, model: &Model, element: &Element, parent: Option<&Element>) {
    let style = style(model, element, parent);
    sheet.class(model, &element.node.name, element, style);
    for child in element.children() {
        add_all(sheet, model, child, Some(element));
    }
}

impl Sheet {
    /// The name for a style of this element, or nothing without a style. Elements with the same
    /// name share it if they look the same.
    pub fn class(&mut self, model: &Model, name: &str, element: &Element, style: Style) -> String {
        if style.is_empty() {
            return String::new();
        }
        let base = kebab(name);
        let mut same = self.rules.iter().filter(|rule| rule.base == base);
        if let Some(rule) = same.clone().find(|rule| rule.style == style) {
            return rule.name.clone();
        }
        let name = match same.by_ref().count() {
            0 => base.clone(),
            count => format!("{base}-{}", count + 1),
        };
        let mut comments: Vec<_> = element
            .notes
            .iter()
            .map(|note| (*note).to_owned())
            .collect();
        if let Content::Picture(index, _) = element.content {
            comments.push(format!("a picture: {}", model.pictures[index].0));
        }
        self.rules.push(Rule {
            base,
            name: name.clone(),
            style,
            comments,
        });
        name
    }
}

impl fmt::Display for Sheet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.variables.is_empty() {
            write!(f, ":root {{\n{}}}\n", self.variables)?;
        }
        for (index, rule) in self.rules.iter().enumerate() {
            if index > 0 || !self.variables.is_empty() {
                writeln!(f)?;
            }
            for comment in &rule.comments {
                writeln!(f, "/* {comment} */")?;
            }
            writeln!(f, ".{} {{", rule.name)?;
            for (property, value) in &rule.style {
                let colon = if *property == VARIABLE { "" } else { ": " };
                writeln!(f, "  {property}{colon}{value};")?;
            }
            writeln!(f, "}}")?;
        }
        Ok(())
    }
}

pub(crate) fn style(model: &Model, element: &Element, parent: Option<&Element>) -> Style {
    let mut style = place(model, element, parent);
    style.extend(look(model, element));
    style
}

/// How the element lies in its parent, and how large it is.
pub(crate) fn place(model: &Model, element: &Element, parent: Option<&Element>) -> Style {
    let mut style = Style::new();
    // The mode is chosen where a component is used, and not by the component.
    let names = element.variables.iter();
    let changed = names.filter_map(|(id, value)| Some((model.variable(*id)?, value)));
    for (name, value) in changed {
        style.push((VARIABLE, format!("{name}: {}", value_text(value))));
    }
    let node = &element.node;
    let Point { mut x, mut y } = node.transform.position;
    let mut size = node.size;
    let mut margin = None;
    if let Content::Picture(_, area) = element.content {
        size = area.size();
        if element.in_flow {
            // The parent only counts the layer itself.
            let sides = [
                area.y0,
                node.size.width - area.x1,
                node.size.height - area.y1,
                area.x0,
            ];
            margin = sides
                .iter()
                .any(|side| side.abs() > 0.005)
                .then(|| shorten(sides.map(px)));
        }
        (x, y) = (x + area.x0, y + area.y0);
    }
    if parent.is_some() && !element.in_flow {
        style.push(("position", "absolute".to_owned()));
        style.push(("left", px(x)));
        style.push(("top", px(y)));
    } else if element.children().any(|child| !child.in_flow) {
        style.push(("position", "relative".to_owned()));
    }
    let layout = parent.and_then(|parent| parent.node.auto_layout());
    let layout = layout.filter(|_| element.in_flow);
    lengths(model, element, layout, size, &mut style);
    if let Some(margin) = margin {
        style.push(("margin", margin));
    }
    if let Some(cell) = node
        .grid
        .filter(|_| layout.is_some_and(|layout| layout.grid.is_some()))
    {
        let span = |start: u16, count: u16| match count {
            1 => (start + 1).to_string(),
            count => format!("{} / span {count}", start + 1),
        };
        style.push(("grid-column", span(cell.column, cell.column_span)));
        style.push(("grid-row", span(cell.row, cell.row_span)));
    }
    let mut transforms = vec![];
    if node.transform.rotation != 0.0 {
        transforms.push(format!("rotate({}deg)", number(node.transform.rotation)));
    }
    if node.transform.flip_x || node.transform.flip_y {
        let sign = |flip| if flip { -1 } else { 1 };
        let (x, y) = (sign(node.transform.flip_x), sign(node.transform.flip_y));
        transforms.push(format!("scale({x}, {y})"));
    }
    if !transforms.is_empty() {
        style.push(("transform", transforms.join(" ")));
    }
    style
}

fn lengths(
    model: &Model,
    element: &Element,
    layout: Option<&AutoLayout>,
    size: Size,
    style: &mut Style,
) {
    let axes = [
        ("width", size.width, BindTarget::Width, Direction::Row),
        ("height", size.height, BindTarget::Height, Direction::Column),
    ];
    let limits = [("min-width", "max-width"), ("min-height", "max-height")];
    let is_picture = matches!(element.content, Content::Picture(..));
    for (axis, (name, length, target, direction)) in axes.into_iter().enumerate() {
        let is_along = |layout: &AutoLayout| layout.grid.is_none() && layout.direction == direction;
        match element.sizing[axis] {
            Sizing::Hug => {}
            Sizing::Fill if let Some(layout) = layout => {
                if is_along(layout) {
                    style.push(("flex", "1 1 0".to_owned()));
                    // Otherwise, a long text would make it wider than its share.
                    let limit = limits[axis].0;
                    if element.node.limits[axis].min.is_none() {
                        style.push((limit, "0".to_owned()));
                    }
                } else if layout.grid.is_some() && direction == Direction::Row {
                    style.push(("justify-self", "stretch".to_owned()));
                } else {
                    style.push(("align-self", "stretch".to_owned()));
                }
            }
            Sizing::Fixed | Sizing::Fill => {
                let bound = model.number(&element.node, target).filter(|_| !is_picture);
                let length = bound.map_or(px(length), |number| length_text(&number));
                style.push((name, length));
                if layout.is_some_and(is_along) {
                    style.push(("flex-shrink", "0".to_owned()));
                }
            }
        }
        let limit = element.node.limits[axis];
        for (name, limit) in [(limits[axis].0, limit.min), (limits[axis].1, limit.max)] {
            if let Some(limit) = limit {
                style.push((name, px(limit)));
            }
        }
    }
}

/// Everything that does not depend on the parent.
pub(crate) fn look(model: &Model, element: &Element) -> Style {
    let mut style = Style::new();
    let node = &element.node;
    if matches!(element.content, Content::Picture(..)) {
        // Color, shadow and opacity are in the picture.
        return style;
    }
    if let Some(layout) = node.auto_layout() {
        arrange(model, element, layout, &mut style);
    }
    if element.clips() {
        style.push(("overflow", "hidden".to_owned()));
    }
    paint(model, element, &mut style);
    if let Content::Text(content) = &element.content {
        text(model, element, content, &mut style);
    }
    style
}

fn arrange(model: &Model, element: &Element, layout: &AutoLayout, style: &mut Style) {
    let gap = bound_length(model, &element.node, BindTarget::Gap);
    let word = |align| match align {
        Align::Start => "start",
        Align::Center => "center",
        Align::End => "end",
    };
    let (horizontal, vertical) = (word(layout.align.horizontal), word(layout.align.vertical));
    if let Some(grid) = &layout.grid {
        let tracks = |tracks: &[Track]| {
            let tracks = tracks.iter().map(|track| match track {
                Track::Fixed(length) => px(*length),
                track => track.to_string(),
            });
            tracks.collect::<Vec<_>>().join(" ")
        };
        style.push(("display", "grid".to_owned()));
        style.push(("grid-template-columns", tracks(&grid.columns)));
        if !grid.rows.is_empty() {
            style.push(("grid-template-rows", tracks(&grid.rows)));
        }
        style.push(("gap", format!("{} {gap}", px(grid.row_gap))));
        style.push(("justify-items", horizontal.to_owned()));
        style.push(("align-items", vertical.to_owned()));
    } else {
        style.push(("display", "flex".to_owned()));
        let (along, across) = match layout.direction {
            Direction::Row => (horizontal, vertical),
            Direction::Column => {
                style.push(("flex-direction", "column".to_owned()));
                (vertical, horizontal)
            }
        };
        let across = match layout.align.baseline && layout.direction == Direction::Row {
            true => "baseline",
            false => across,
        };
        let along = match layout.gap {
            Gap::Auto => "space-between",
            Gap::Fixed(_) => along,
        };
        if along != "start" {
            style.push(("justify-content", along.to_owned()));
        }
        style.push(("align-items", across.to_owned()));
        if let Some(row_gap) = layout.wrap {
            style.push(("flex-wrap", "wrap".to_owned()));
            style.push(("gap", format!("{} {gap}", px(row_gap))));
        } else if gap != "0" {
            style.push(("gap", gap));
        }
    }
    if layout.padding != [0.0; 4] {
        let sides = BindTarget::PADDING;
        let sides = sides.map(|side| bound_length(model, &element.node, side));
        style.push(("padding", shorten(sides)));
    }
}

/// A length of the layer, or the variable that decides about it.
fn bound_length(model: &Model, node: &Node, target: BindTarget) -> String {
    let number = model.number(node, target);
    number.map_or("0".to_owned(), |number| length_text(&number))
}

fn paint(model: &Model, element: &Element, style: &mut Style) {
    let node = &element.node;
    let is_text = matches!(element.content, Content::Text(_));
    // CSS names the front one first.
    let fills: Vec<_> = element.fills().rev().collect();
    if is_text {
        match fills[..] {
            [] => style.push(("color", "transparent".to_owned())),
            [fill, ..] if fill.gradient().is_none() => {
                style.push(("color", fill_text(model, fill, node.size, true)));
            }
            _ => {
                style.push(("background", backgrounds(model, &fills, node.size)));
                style.push(("background-clip", "text".to_owned()));
                style.push(("color", "transparent".to_owned()));
            }
        }
    } else if !fills.is_empty() {
        style.push(("background", backgrounds(model, &fills, node.size)));
    }
    if node.kind == NodeKind::FULL_ELLIPSE {
        style.push(("border-radius", "50%".to_owned()));
    } else if node.has_corners() && node.corner_radii != [0.0; 4] {
        let radii = BindTarget::RADII.map(|corner| bound_length(model, node, corner));
        style.push(("border-radius", shorten(radii)));
    }
    let mut shadows = vec![];
    if let Some((stroke, color)) = element.stroke() {
        let color = color_text(model, color, stroke.fill.opacity);
        let width = model.number(node, BindTarget::StrokeWidth);
        let line = match stroke.dashes {
            Some(_) => "dashed",
            None => "solid",
        };
        match (is_text, stroke.even_width(), width) {
            (true, Some(even), _) => {
                style.push(("-webkit-text-stroke", format!("{} {color}", px(even))));
            }
            // An outline takes no space, like our strokes. A border would.
            (false, Some(even), Some(width)) => {
                style.push(("outline", format!("{} {line} {color}", length_text(&width))));
                let offset = match stroke.position {
                    StrokePosition::Inside => -even,
                    StrokePosition::Center => -even / 2.0,
                    StrokePosition::Outside => 0.0,
                };
                if offset != 0.0 {
                    style.push(("outline-offset", px(offset)));
                }
            }
            _ => {
                let [top, right, bottom, left] = stroke.sides.unwrap_or([stroke.width; 4]);
                for (x, y) in [(0.0, top), (-right, 0.0), (0.0, -bottom), (left, 0.0)] {
                    if (x, y) != (0.0, 0.0) {
                        shadows.push(format!("inset {} {} 0 {color}", px(x), px(y)));
                    }
                }
            }
        }
    }
    effects(model, element, shadows, style);
    if node.opacity < 1.0 {
        style.push(("opacity", number(node.opacity)));
    }
    if let Some(blend) = node.blend.and_then(blend_name) {
        style.push(("mix-blend-mode", blend.to_owned()));
    }
}

fn effects(model: &Model, element: &Element, mut shadows: Vec<String>, style: &mut Style) {
    let is_text = matches!(element.content, Content::Text(_));
    let has_box = element.fills().next().is_some() && !is_text;
    let (mut filters, mut behind, mut text_shadows, mut masks) = (vec![], vec![], vec![], vec![]);
    for effect in element.effects() {
        match &effect.kind {
            EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => {
                let color = color_text(model, shadow.color, 1.0);
                let Vec2 { x, y } = shadow.offset;
                let place = format!("{} {} {}", px(x), px(y), px(shadow.blur));
                let is_inner = matches!(effect.kind, EffectKind::InnerShadow(_));
                let spread = match shadow.spread {
                    0.0 => String::new(),
                    spread => format!(" {}", px(spread)),
                };
                // The first one is in front, as with fills.
                if is_inner {
                    shadows.insert(0, format!("inset {place}{spread} {color}"));
                } else if has_box {
                    shadows.insert(0, format!("{place}{spread} {color}"));
                } else if is_text {
                    text_shadows.insert(0, format!("{place} {color}"));
                } else {
                    filters.push(format!("drop-shadow({place} {color})"));
                }
            }
            // Filters count the standard deviation, which is half of what shadows count.
            EffectKind::LayerBlur(blur) => filters.push(format!("blur({})", px(blur.blur / 2.0))),
            EffectKind::BackgroundBlur(blur) | EffectKind::Glass(Glass { blur, .. }) => {
                behind.push(format!("blur({})", px(blur.blur / 2.0)));
            }
            EffectKind::MaskFade(fade) => {
                if !fade.x.is_empty() {
                    masks.push(mask_fade_gradient("to right", &fade.x));
                }
                if !fade.y.is_empty() {
                    masks.push(mask_fade_gradient("to bottom", &fade.y));
                }
            }
            EffectKind::Noise(_) | EffectKind::Texture(_) => {}
        }
    }
    for (property, values, between) in [
        ("box-shadow", shadows, ", "),
        ("text-shadow", text_shadows, ", "),
        ("filter", filters, " "),
        ("backdrop-filter", behind, " "),
    ] {
        if !values.is_empty() {
            style.push((property, values.join(between)));
        }
    }
    if !masks.is_empty() {
        let intersect = masks.len() > 1;
        style.push(("mask-image", masks.join(", ")));
        if intersect {
            style.push(("mask-composite", "intersect".to_owned()));
        }
    }
}

fn mask_fade_gradient(direction: &str, stops: &[draftnook_doc::FadeStop]) -> String {
    let color = |alpha: f64| {
        if (alpha - 1.0).abs() <= 1e-4 {
            "black".to_owned()
        } else if alpha.abs() <= 1e-4 {
            "transparent".to_owned()
        } else {
            format!("rgb(0 0 0 / {}%)", number(alpha * 100.0))
        }
    };
    if let [only] = stops {
        let c = color(only.alpha);
        return format!("linear-gradient({direction}, {c}, {c})");
    }
    let formatted: Vec<_> = stops
        .iter()
        .map(|stop| format!("{} {}%", color(stop.alpha), number(stop.offset * 100.0)))
        .collect();
    format!("linear-gradient({direction}, {})", formatted.join(", "))
}

fn text(model: &Model, element: &Element, content: &TextContent, style: &mut Style) {
    // Names with spaces or numbers need quotes, and all others may have them.
    let family = content
        .family
        .replace(|c: char| c.is_control() || "\"'\\;<>`${}".contains(c), "");
    style.push(("font-family", format!("\"{family}\", sans-serif")));
    let size = model.number(&element.node, BindTarget::FontSize);
    style.push((
        "font-size",
        size.map_or(px(content.size), |size| length_text(&size)),
    ));
    style.push(("font-weight", content.weight.to_string()));
    if content.italic {
        style.push(("font-style", "italic".to_owned()));
    }
    let line_height = content.line_height.map_or("1.2".to_owned(), px);
    style.push(("line-height", line_height));
    if content.letter_spacing != 0.0 {
        // Four digits, because this is a share of the size.
        let spacing = (content.letter_spacing * 100.0).round() / 10_000.0;
        style.push(("letter-spacing", format!("{spacing}em")));
    }
    if content.tabular_numbers {
        style.push(("font-variant-numeric", "tabular-nums".to_owned()));
    }
    let align = match content.align {
        TextAlign::Left => None,
        TextAlign::Center => Some("center"),
        TextAlign::Right => Some("right"),
        TextAlign::Justified => Some("justify"),
    };
    let case = match content.case {
        TextCase::Original => None,
        TextCase::Upper => Some("uppercase"),
        TextCase::Lower => Some("lowercase"),
        TextCase::Title => Some("capitalize"),
    };
    let lines = match (content.underline, content.strikethrough) {
        (false, false) => None,
        (true, false) => Some("underline"),
        (false, true) => Some("line-through"),
        (true, true) => Some("underline line-through"),
    };
    let space = match content.sizing {
        TextSizing::AutoWidth => "pre",
        TextSizing::AutoHeight | TextSizing::Fixed => "pre-wrap",
    };
    let vertical = match (content.sizing, content.vertical) {
        (TextSizing::Fixed, VerticalAlign::Middle) => Some("center"),
        (TextSizing::Fixed, VerticalAlign::Bottom) => Some("end"),
        _ => None,
    };
    for (property, value) in [
        ("text-align", align),
        ("text-transform", case),
        ("text-decoration", lines),
        ("white-space", Some(space)),
        ("align-content", vertical),
    ] {
        if let Some(value) = value {
            style.push((property, value.to_owned()));
        }
    }
    if let Some(lines) = content.max_lines {
        style.push(("display", "-webkit-box".to_owned()));
        style.push(("-webkit-box-orient", "vertical".to_owned()));
        style.push(("-webkit-line-clamp", lines.to_string()));
        style.push(("overflow", "hidden".to_owned()));
    }
}

/// `16px`, and `0` without a unit.
fn px(value: f64) -> String {
    match number(value).as_str() {
        "0" => "0".to_owned(),
        value => format!("{value}px"),
    }
}

fn length_text(number: &Number) -> String {
    match number.variable {
        Some(name) => format!("var(--{name})"),
        None => px(number.value),
    }
}

/// `1px 2px 1px 2px` is `1px 2px`.
fn shorten([top, right, bottom, left]: [String; 4]) -> String {
    match (top == bottom, right == left, top == right) {
        (true, true, true) => top,
        (true, true, false) => format!("{top} {right}"),
        _ => format!("{top} {right} {bottom} {left}"),
    }
}

/// `opacity` is that of the fill, which a variable does not contain.
fn color_text(model: &Model, color: Color, opacity: f64) -> String {
    let Some(name) = color.variable.and_then(|id| model.variable(id)) else {
        return hex(color);
    };
    if opacity < 1.0 {
        let percent = number(opacity * 100.0);
        return format!("color-mix(in srgb, var(--{name}) {percent}%, transparent)");
    }
    format!("var(--{name})")
}

fn backgrounds(model: &Model, fills: &[&Fill], size: Size) -> String {
    let count = fills.len();
    let texts = fills.iter().enumerate();
    // Only the last one may be a plain color.
    let texts = texts.map(|(index, fill)| fill_text(model, fill, size, index + 1 == count));
    texts.collect::<Vec<_>>().join(", ")
}

fn fill_text(model: &Model, fill: &Fill, size: Size, may_be_color: bool) -> String {
    match (fill.color(), fill.gradient()) {
        (Some(color), _) if may_be_color => color_text(model, color, fill.opacity),
        (Some(color), _) => {
            let color = color_text(model, color, fill.opacity);
            format!("linear-gradient({color}, {color})")
        }
        (None, Some(gradient)) => gradient_text(model, gradient, fill.opacity, size),
        (None, None) => "none".to_owned(),
    }
}

fn gradient_text(model: &Model, gradient: &Gradient, opacity: f64, size: Size) -> String {
    let to_layer = gradient.to_layer(size);
    let stops = |place: &dyn Fn(f64) -> f64| {
        let stops = gradient.stops.iter().map(|stop| {
            let color = match stop.color.variable {
                Some(_) => color_text(model, stop.color, opacity),
                None => hex(stop.color.with_alpha(stop.color.alpha * opacity as f32)),
            };
            format!("{color} {}%", number(place(stop.offset) * 100.0))
        });
        stops.collect::<Vec<_>>().join(", ")
    };
    let center = to_layer * Point::ZERO;
    let at = format!("{} {}", px(center.x), px(center.y));
    match gradient.kind {
        GradientKind::Linear => {
            // Across the layer, the offset grows evenly along one direction. In CSS, the
            // gradient starts and ends where lines across it touch the corners.
            let [a, _, c, _, start, _] = to_layer.inverse().as_coeffs();
            let growth = Vec2::new(a, c);
            let length = growth.hypot().max(1e-9);
            let direction = growth / length;
            let half = (size.width * direction.x.abs() + size.height * direction.y.abs()) / 2.0;
            let middle = a * size.width / 2.0 + c * size.height / 2.0 + start;
            let place = |offset| ((offset - middle) / length + half) / (2.0 * half).max(1e-9);
            let angle = direction
                .x
                .atan2(-direction.y)
                .to_degrees()
                .rem_euclid(360.0);
            format!("linear-gradient({}deg, {})", number(angle), stops(&place))
        }
        GradientKind::Radial | GradientKind::Diamond => {
            let radius = |end: Point| px((to_layer * end - center).hypot());
            let radii = [radius(Point::new(1.0, 0.0)), radius(Point::new(0.0, 1.0))];
            let [width, height] = match gradient.transform.as_coeffs() {
                // Turned by 90 degrees, both have swapped places.
                [a, b, ..] if b.abs() > a.abs() => [radii[1].clone(), radii[0].clone()],
                _ => radii,
            };
            format!(
                "radial-gradient({width} {height} at {at}, {})",
                stops(&|offset| offset)
            )
        }
        GradientKind::Angular => {
            let right = to_layer * Point::new(1.0, 0.0) - center;
            // CSS starts at the top.
            let angle = (right.atan2().to_degrees() + 90.0).rem_euclid(360.0);
            let angle = number(angle);
            format!(
                "conic-gradient(from {angle}deg at {at}, {})",
                stops(&|offset| offset)
            )
        }
    }
}

/// `None` for the usual way.
pub(crate) fn blend_name(blend: BlendMode) -> Option<&'static str> {
    Some(match blend {
        BlendMode::Normal => return None,
        BlendMode::Darken => "darken",
        BlendMode::Multiply | BlendMode::LinearBurn => "multiply",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::Lighten => "lighten",
        BlendMode::Screen => "screen",
        BlendMode::LinearDodge => "plus-lighter",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::Overlay => "overlay",
        BlendMode::SoftLight => "soft-light",
        BlendMode::HardLight => "hard-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
    })
}
