//! Layers as lines, in the words that a script uses. So an agent can change such a line and
//! send it back.

use std::collections::BTreeMap;

use draftnook_doc::Document;
use serde_json::{Map, Value};

use super::parse::{escaped, quoted};
use super::props::{find_variable, is_taken};
use crate::ids;

type Fields = Map<String, Value>;

/// Two digits are enough to judge a layout, and shorter to read.
pub(super) fn number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    // Without a minus in front of zero.
    (rounded + 0.0).to_string()
}

fn word(value: &Value) -> String {
    match value {
        Value::Number(value) => number(value.as_f64().unwrap_or_default()),
        Value::String(text) => quoted(text),
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(word).collect();
            items.join(",")
        }
        value => value.to_string(),
    }
}

pub(super) fn text<'a>(fields: &'a Value, name: &str) -> &'a str {
    fields[name].as_str().unwrap_or_default()
}

/// ` name=value` for each field that has no better form.
pub(super) fn others(fields: &Fields) -> String {
    let others = fields.iter().map(|(name, value)| match value {
        Value::Array(_) | Value::Object(_) => format!(" {name}={value}"),
        value => format!(" {name}={}", word(value)),
    });
    others.collect()
}

/// `1-3 7` for 1, 2, 3 and 7. Works for `v1` and the other kinds as well.
pub(super) fn ranges(ids: &[String]) -> String {
    let split = |id: &str| {
        let start = id.find(|c: char| c.is_ascii_digit()).unwrap_or(id.len());
        let (kind, number) = id.split_at(start);
        Some((kind.to_owned(), number.parse::<u64>().ok()?))
    };
    let mut ranges: Vec<(&String, &String)> = vec![];
    for id in ids {
        let follows = ranges.last().is_some_and(|(_, last)| {
            let (last, next) = (split(last), split(id));
            last.is_some_and(|(kind, number)| next == Some((kind, number + 1)))
        });
        match ranges.last_mut() {
            Some((_, last)) if follows => *last = id,
            _ => ranges.push((id, id)),
        }
    }
    let ranges = ranges.into_iter().map(|(first, last)| match first == last {
        true => first.clone(),
        false => format!("{first}-{last}"),
    });
    ranges.collect::<Vec<_>>().join(" ")
}

/// A line whose look can be replaced by a style that several lines share.
#[derive(Default)]
struct Row {
    before: String,
    look: String,
    after: String,
}

impl Row {
    fn text(&self, look: &str) -> String {
        let words = [&self.before, look, &self.after];
        let words: Vec<_> = words.into_iter().filter(|word| !word.is_empty()).collect();
        words.join(" ")
    }
}

pub(super) struct Writer<'a> {
    pub document: &'a Document,
}

impl Writer<'_> {
    /// `$ink` instead of `v3`, and `#FFF` instead of `#FFFFFFFF`.
    pub fn color(&self, color: &str) -> String {
        if ids::read_variable(color).is_some() {
            return self.variable(color);
        }
        let digits = color.strip_prefix('#').unwrap_or_default().as_bytes();
        let digits = match digits {
            [rest @ .., b'F', b'F'] if rest.len() == 6 => rest,
            digits => digits,
        };
        let is_short =
            matches!(digits.len(), 6 | 8) && digits.chunks(2).all(|two| two[0] == two[1]);
        let step = if is_short { 2 } else { 1 };
        let digits = digits.iter().step_by(step).map(|digit| char::from(*digit));
        format!("#{}", digits.collect::<String>())
    }

    /// Its name, if this is clear.
    pub fn variable(&self, id: &str) -> String {
        let variable = ids::read_variable(id).and_then(|id| self.document.variable(id));
        let name = variable.map(|variable| quoted(&variable.name));
        let name = name.filter(|name| find_variable(self.document, name) == Ok(id.to_owned()));
        format!("${}", name.as_deref().unwrap_or(id))
    }

    fn paint(&self, fill: &Value) -> String {
        let Value::Object(gradient) = fill else {
            return self.color(fill.as_str().unwrap_or_default());
        };
        let mut parts: Vec<_> = gradient.get("angle").map(word).into_iter().collect();
        for stop in fill["stops"].as_array().into_iter().flatten() {
            let color = self.color(text(stop, "color"));
            parts.push(format!("{color}@{}", stop["at"]));
        }
        format!("{}({})", text(fill, "gradient"), parts.join(","))
    }

    /// A single layer.
    pub fn line(&self, layer: &Value) -> String {
        let row = self.row(layer, None, "");
        row.text(&row.look)
    }

    /// `parent` is the layer around it. `inside` says what is inside, if the lines below do not.
    fn row(&self, layer: &Value, parent: Option<&Value>, inside: &str) -> Row {
        let mut props = layer["props"].as_object().cloned().unwrap_or_default();
        let empty = Map::new();
        let bindings = layer["bindings"].as_object().unwrap_or(&empty);
        let is_bound = |name: &str| bindings.contains_key(name);
        let mut before: Vec<String> = vec![];
        let kind = text(layer, "kind");
        let shown = if kind == "rectangle" { "rect" } else { kind };
        for part in [text(layer, "id"), shown, text(layer, "component")] {
            before.extend((!part.is_empty()).then(|| part.to_owned()));
        }
        let is_text = kind == "text";
        before.extend(place(&mut props, parent, is_text));

        let mut look = vec![];
        let is_shape = matches!(kind, "rectangle" | "ellipse" | "star" | "polygon" | "text");
        let also = layer["also"].as_array().into_iter().flatten();
        let also: Vec<_> = also.filter_map(Value::as_str).collect();
        match props.remove("fill") {
            Some(fill) => look.push(self.paint(&fill)),
            None if is_shape && !also.iter().any(|also| also.contains("fill")) => {
                look.push("none".to_owned());
            }
            None => {}
        }
        let weight = props.remove("font_weight");
        let weight = weight.as_ref().map_or("400".to_owned(), word);
        match props.remove("font_size") {
            Some(_) if is_bound("font_size") => look.push(format!("font_weight={weight}")),
            Some(size) => look.push(format!("{}/{weight}", word(&size))),
            None => {}
        }
        if let Some(font) = props.remove("font").filter(|font| font != "Inter") {
            look.push(format!("font={}", word(&font)));
        }
        if let Some(spacing) = props.remove("letter_spacing") {
            look.push(format!("{}%", word(&spacing)));
        }

        let mut after = self.edges(&mut props);
        // Without a gap, unless a grid has others.
        if props.get("gap").and_then(Value::as_f64) == Some(0.0)
            && props.get("layout").is_none_or(|layout| layout != "grid")
        {
            props.remove("gap");
        }
        // Frames clip unless they say something else.
        if props.get("clip") == Some(&true.into()) {
            props.remove("clip");
        }
        let name = props.remove("name").unwrap_or_default();
        let name = name.as_str().unwrap_or_default();
        let content = props.remove("text").unwrap_or_default();
        let content = content.as_str().filter(|_| is_text);
        for (name, value) in props.iter().filter(|(name, _)| !is_bound(name)) {
            after.push(match value {
                Value::Bool(true) => name.clone(),
                value => format!("{name}={}", word(value)),
            });
        }
        for (property, variable) in bindings {
            if property != "fill" && property != "stroke" {
                let variable = self.variable(variable.as_str().unwrap_or_default());
                after.push(format!("{property}={variable}"));
            }
        }
        for (name, value) in layer["values"].as_object().unwrap_or(&empty) {
            // Such a property could also be one of the layer itself.
            let name = match is_taken(name) {
                true => format!("\"{name}\""),
                false => quoted(name),
            };
            let value = match value.as_str() {
                Some(text @ ("true" | "false")) => format!("\"{text}\""),
                _ => word(value),
            };
            after.push(format!("{name}={value}"));
        }
        after.extend(modes(layer));
        if !also.is_empty() {
            after.push(format!("(also {})", also.join("; ")));
        }
        if !inside.is_empty() {
            after.push(inside.to_owned());
        } else if let Some(count) = layer["child_count"].as_u64() {
            after.push(format!("({count} children)"));
        }
        match content {
            Some(content) => {
                let start = name.strip_suffix('…').unwrap_or(name);
                if !name.is_empty() && !content.starts_with(start) {
                    after.push(format!("name={}", quoted(name)));
                }
                after.push(format!(": {}", escaped(content)));
            }
            None if !name.is_empty() => after.push(format!(": {}", escaped(name))),
            None => {}
        }
        // Only texts have looks that repeat often enough.
        if !is_text {
            before.append(&mut look);
        }
        Row {
            before: before.join(" "),
            look: look.join(" "),
            after: after.join(" "),
        }
    }

    /// Stroke, effects and padding.
    fn edges(&self, props: &mut Fields) -> Vec<String> {
        let mut all = vec![];
        let width = props.remove("stroke_width");
        let position = props.remove("stroke_position");
        match (props.remove("stroke"), width) {
            (Some(stroke), width) => {
                let mut stroke = self.color(stroke.as_str().unwrap_or_default());
                let width = width.unwrap_or_else(|| 1.into());
                if width.as_f64() != Some(1.0) || position.is_some() {
                    stroke += &format!(",{}", word(&width));
                }
                if let Some(position) = &position {
                    stroke += &format!(",{}", word(position));
                }
                all.push(format!("stroke={stroke}"));
            }
            (None, Some(width)) => all.push(format!("stroke_width={}", word(&width))),
            (None, None) => {}
        }
        let effects = props.remove("effects").unwrap_or_default();
        let effects = effects.as_array().into_iter().flatten();
        let mut kinds: Vec<(&str, Vec<String>)> = vec![];
        for effect in effects {
            let kind = match text(effect, "kind") {
                "drop_shadow" => "shadow",
                "layer_blur" => "blur",
                "background_blur" => "backdrop_blur",
                kind => kind,
            };
            let value = match effect["color"].as_str() {
                Some(color) => {
                    let numbers = ["x", "y", "blur", "spread"].map(|name| match &effect[name] {
                        Value::Null => "0".to_owned(),
                        value => word(value),
                    });
                    format!("{},{}", numbers.join(","), self.color(color))
                }
                None => word(&effect["blur"]),
            };
            match kinds.iter_mut().find(|(other, _)| *other == kind) {
                Some((_, values)) => values.push(value),
                None => kinds.push((kind, vec![value])),
            }
        }
        let effects = kinds.into_iter();
        all.extend(effects.map(|(kind, values)| format!("{kind}={}", values.join(";"))));
        if let Some(Value::Array(sides)) = props.remove("padding") {
            let sides: Vec<_> = sides.iter().map(word).collect();
            let short = match &sides[..] {
                [top, right, bottom, left] if top == bottom && right == left => {
                    match top == right {
                        true => &sides[..1],
                        false => &sides[..2],
                    }
                }
                sides => sides,
            };
            all.push(format!("padding={}", short.join(",")));
        }
        all
    }

    /// A layer or a page with everything in it, one line each. With `paths`, also the single
    /// parts of drawings, which nobody changes one by one.
    pub fn tree(&self, root: &Value, skip: usize, paths: bool) -> String {
        let mut rows = vec![];
        self.add(root, None, 0, skip, paths, &mut rows);
        let mut counts: Vec<(&str, usize)> = vec![];
        for (_, row) in &rows {
            // One word is as short as the name of a style.
            if row.look.contains(' ') {
                match counts.iter_mut().find(|(look, _)| *look == row.look) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((&row.look, 1)),
                }
            }
        }
        counts.retain(|(_, count)| *count >= 3);
        counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let names = counts.iter().enumerate();
        let names = names.map(|(index, (look, _))| (*look, format!(".t{}", index + 1)));
        let names: Vec<_> = names.collect();
        let mut lines: Vec<_> = names
            .iter()
            .map(|(look, name)| format!("{name} {look}"))
            .collect();
        let by_look: BTreeMap<_, _> = names.into_iter().collect();
        for (depth, row) in &rows {
            let look = by_look.get(row.look.as_str()).unwrap_or(&row.look);
            lines.push(" ".repeat(*depth) + &row.text(look));
        }
        lines.join("\n")
    }

    fn add(
        &self,
        layer: &Value,
        parent: Option<&Value>,
        depth: usize,
        skip: usize,
        paths: bool,
        rows: &mut Vec<(usize, Row)>,
    ) {
        let is_folded = parent.is_some() && !paths && is_drawing(layer) && count_paths(layer) > 1;
        if is_folded {
            let inside = format!("({} paths)", count_paths(layer));
            rows.push((depth, self.row(layer, parent, &inside)));
            return;
        }
        rows.push((depth, self.row(layer, parent, "")));
        let plain = |before: String| Row {
            before,
            ..Row::default()
        };
        for interaction in layer["interactions"].as_array().into_iter().flatten() {
            rows.push((depth + 1, plain(self.interaction(interaction))));
        }
        let children = layer["children"].as_array().map_or(&[][..], |all| all);
        for child in children {
            self.add(child, Some(layer), depth + 1, 0, paths, rows);
        }
        if layer["next"].is_string() {
            let end = skip + children.len();
            let of = match parent {
                Some(_) => format!("tree {} ", text(layer, "id")),
                None => String::new(),
            };
            rows.push((depth + 1, plain(format!("more: {of}skip={end}"))));
        }
    }

    /// As in a script, but without the ID of the layer.
    fn interaction(&self, interaction: &Value) -> String {
        let mut trigger = text(interaction, "trigger").to_owned();
        for name in ["key", "delay"] {
            if !interaction[name].is_null() {
                trigger += &format!("={}", word(&interaction[name]));
            }
        }
        let actions = interaction["actions"].as_array().into_iter().flatten();
        let actions: Vec<_> = actions.map(|action| self.action(action)).collect();
        format!("on {trigger} {}", actions.join(" then "))
    }

    fn action(&self, action: &Value) -> String {
        let mut words = vec![text(action, "action").to_owned()];
        for name in ["target", "url"] {
            words.extend(action[name].as_str().map(quoted));
        }
        if let Some(variable) = action["variable"].as_str() {
            words.push(self.variable(variable));
            words.push(quoted(text(action, "to")));
        }
        if let Some(collection) = action["collection"].as_str() {
            let mode = quoted(text(action, "mode"));
            words.push(format!("{}:{mode}", quoted(collection)));
        }
        let place = action["place"].as_str();
        words.extend(
            place
                .filter(|place| *place != "center")
                .map(|place| format!("place={place}")),
        );
        for name in ["dims", "closes_outside"] {
            words.extend((action[name] == false).then(|| format!("{name}=false")));
        }
        let transition = &action["transition"];
        let kind = transition["kind"].as_str();
        if let Some(kind) = kind.filter(|kind| *kind != "instant") {
            words.push(kind.to_owned());
            let from = transition["from"].as_str();
            words.extend(from.map(|from| format!("from={from}")));
            words.push(format!("{}ms", word(&transition["duration"])));
            let easing = &transition["easing"];
            words.push(match easing.as_object().and_then(|all| all.iter().next()) {
                Some((kind, numbers)) => format!("easing={kind}({})", word(numbers)),
                None => format!("easing={}", easing.as_str().unwrap_or_default()),
            });
        }
        words.join(" ")
    }
}

/// The words for the place and the size. A layer in a layout has no place of its own, and a
/// size that follows from the content is in brackets.
fn place(props: &mut Fields, parent: Option<&Value>, is_text: bool) -> Vec<String> {
    let has_layout = |props: &Value| props["layout"].as_str().is_some_and(|name| name != "none");
    let is_absolute = props.get("absolute") == Some(&true.into());
    let is_arranged = !is_absolute && parent.is_some_and(|parent| has_layout(&parent["props"]));
    let mut take = |name: &str| props.remove(name);
    let modes = [take("width_mode"), take("height_mode")];
    let modes = modes.map(|mode| mode.and_then(|mode| mode.as_str().map(str::to_owned)));
    let zero = || Value::from(0);
    let [x, y] = [take("x"), take("y")].map(|at| word(&at.unwrap_or_else(zero)));
    let (Some(width), Some(height)) = (take("width"), take("height")) else {
        return vec![];
    };
    let (width, height) = (word(&width), word(&height));
    let at = (!is_arranged).then(|| format!("{x},{y}"));
    let layout = props.get("layout").and_then(Value::as_str);
    let layout = layout.filter(|name| *name != "none");
    let hugs = |mode: &Option<String>| mode.as_deref() == Some("hug");
    if modes.iter().all(hugs) && (is_text || layout.is_some()) {
        return at
            .into_iter()
            .chain([format!("({width}x{height})")])
            .collect();
    }
    if is_text && modes[0].is_none() && hugs(&modes[1]) {
        return vec![match at {
            Some(at) => format!("{at},{width}"),
            None => format!("w={width}"),
        }];
    }
    let mut words = vec![match at {
        Some(at) => format!("{at},{width},{height}"),
        None => format!("{width}x{height}"),
    }];
    for (name, mode) in ["w", "h"].into_iter().zip(modes) {
        words.extend(mode.map(|mode| format!("{name}={mode}")));
    }
    words
}

/// ` mode=Theme:Dark` for each collection.
pub(super) fn modes(of: &Value) -> Vec<String> {
    let modes = of["modes"].as_object().into_iter().flatten();
    let modes = modes.map(|(collection, mode)| {
        let mode = mode.as_str().unwrap_or_default();
        format!("mode={}:{}", quoted(collection), quoted(mode))
    });
    modes.collect()
}

/// Whether there is nothing but paths in this layer, as in an icon.
fn is_drawing(layer: &Value) -> bool {
    let children = layer["children"].as_array().map_or(&[][..], |all| all);
    let is_plain = |layer: &Value| {
        matches!(text(layer, "kind"), "group" | "frame")
            && layer["props"]["layout"].is_null()
            && layer["interactions"].is_null()
    };
    let is_part = |layer: &Value| text(layer, "kind") == "path" || is_drawing(layer);
    is_plain(layer) && !children.is_empty() && children.iter().all(is_part)
}

fn count_paths(layer: &Value) -> usize {
    let children = layer["children"].as_array().into_iter().flatten();
    usize::from(text(layer, "kind") == "path") + children.map(count_paths).sum::<usize>()
}
