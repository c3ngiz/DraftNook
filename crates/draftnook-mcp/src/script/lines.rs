//! Layers as lines, in the words that a script uses. So an agent can change such a line and
//! send it back.

use draftnook_doc::{Document, Node, NodeId, NodeKind, PropertyKind};
use serde_json::{Map, Value};

use super::fold::{self, Layer};
use super::parse::{Read, escaped, quoted};
use super::props::{find_variable, is_taken, is_weight, number as number_of};
use crate::queue::Design;
use crate::{ids, read};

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

/// What a tree shows on request.
#[derive(Clone, Copy, Default)]
pub(super) struct Shown {
    /// The single parts of drawings, which nobody changes one by one.
    pub paths: bool,
    /// How large the layers are that follow their content.
    pub sizes: bool,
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

    /// What is where on the page: only IDs, names and texts. Enough to change most things, and
    /// a third of a tree.
    pub fn outline(&self, design: &Design) -> String {
        /// A page of a design system can have thousands.
        const MOST: usize = 400;
        let shown = design.editor.page();
        let mut lines = vec![];
        for page in self.document.pages() {
            let count = page.children.len();
            let about = match page.id == shown {
                true => String::new(),
                false => format!(" ({count} layers)"),
            };
            lines.push(format!("{} : {}{about}", ids::page(page.id), page.name));
            if page.id == shown {
                let mut rest = MOST;
                self.outline_of(&page.children, 0, &mut rest, &mut lines);
            }
        }
        lines.join("\n")
    }

    /// The layer with its properties, and what is in it as an outline.
    pub fn outline_in(&self, design: &Design, id: &str) -> Read<String> {
        const MOST: usize = 400;
        /// Of what instances show, only a real tree tells what is different.
        const DEPTH: u32 = 2;
        let layer = ids::read_layer(id);
        let node = layer.and_then(|id| Some((id, self.document.node(id)?)));
        let Some((layer, node)) = node.filter(|(id, _)| self.document.origin(*id).is_none()) else {
            let layers = read::layers(design, Some(id), DEPTH, 0, false)?;
            return Ok(self.tree(design, &layers, 0, Shown::default()));
        };
        let inside = self.outlined(layer, node);
        let depth = if inside.is_empty() { DEPTH } else { 0 };
        let mut own = read::layers(design, Some(id), depth, 0, false)?;
        if let Some(own) = own.as_object_mut().filter(|_| !inside.is_empty()) {
            own.remove("child_count");
        }
        let mut lines = vec![self.tree(design, &own, 0, Shown::default())];
        self.outline_of(inside, 1, &mut MOST.clone(), &mut lines);
        Ok(lines.join("\n"))
    }

    fn outline_of(&self, all: &[NodeId], depth: usize, rest: &mut usize, lines: &mut Vec<String>) {
        let indent = " ".repeat(depth);
        let mut single: Vec<String> = vec![];
        for (index, id) in all.iter().enumerate() {
            let Some(node) = self.document.node(*id) else {
                continue;
            };
            let Some(less) = rest.checked_sub(1) else {
                single.push(format!("{} more", all.len() - index));
                break;
            };
            *rest = less;
            let inside = self.outlined(*id, node);
            if inside.is_empty() {
                single.push(self.outline_line(*id, node));
                continue;
            }
            if !single.is_empty() {
                lines.push(format!("{indent}{}", single.join(" | ")));
                single.clear();
            }
            let line = format!("{indent}{}", self.outline_line(*id, node));
            let nodes = inside.iter();
            let nodes = nodes.filter_map(|id| Some((*id, self.document.node(*id)?)));
            let mut others = nodes.clone();
            let is_flat = others.all(|(id, node)| self.outlined(id, node).is_empty());
            if is_flat && inside.len() <= *rest {
                *rest -= inside.len();
                let parts = nodes.map(|(id, node)| self.outline_line(id, node));
                lines.push(format!(
                    "{line} ({})",
                    parts.collect::<Vec<_>>().join(" | ")
                ));
            } else {
                lines.push(line);
                self.outline_of(inside, depth + 1, rest, lines);
            }
        }
        if !single.is_empty() {
            lines.push(format!("{indent}{}", single.join(" | ")));
        }
    }

    /// The layers in it that the outline shows. Instances and drawings are one thing.
    fn outlined<'a>(&self, id: NodeId, node: &'a Node) -> &'a [NodeId] {
        let inside = node
            .children
            .iter()
            .filter_map(|id| self.document.node(*id));
        let is_drawing = {
            let mut inside = inside;
            inside.all(|node| matches!(node.kind, NodeKind::Path(..)))
        };
        match self.document.instance(id).is_some() || is_drawing {
            true => &[],
            false => &node.children,
        }
    }

    fn outline_line(&self, id: NodeId, node: &Node) -> String {
        const MOST: usize = 30;
        let kind = match (&node.component, self.document.instance(id)) {
            (Some(_), _) => " component",
            (_, Some(_)) => " instance",
            _ => "",
        };
        let id = ids::layer(id);
        let texts = node.kind.texts();
        let content = match &node.kind {
            NodeKind::Text(_) => texts.first().map_or("", |content| content.text.as_str()),
            _ => &node.name,
        };
        let mut start = escaped(&content.chars().take(MOST).collect::<String>());
        if content.chars().count() > MOST {
            start.push('…');
        }
        format!("{id}{kind} {start}")
    }

    /// A single layer.
    pub fn line(&self, layer: &Value) -> String {
        self.layer(layer, None, Shown::default()).text()
    }

    /// The short ID of a layer: `130/117` is layer 117 of the component in the instance 130.
    pub fn id(&self, id: &str) -> String {
        let origin = ids::read_layer(id).and_then(|id| self.document.origin(id));
        let Some(origin) = origin.filter(|origin| !origin.path.is_empty()) else {
            return id.to_owned();
        };
        let path = origin.path.iter().map(|id| ids::layer(*id));
        let all: Vec<_> = [ids::layer(origin.instance)]
            .into_iter()
            .chain(path)
            .collect();
        all.join("/")
    }

    /// Without the layers inside. `parent` is the layer around it.
    fn layer(&self, layer: &Value, parent: Option<&Value>, shown: Shown) -> Layer {
        let mut props = layer["props"].as_object().cloned().unwrap_or_default();
        let empty = Map::new();
        let bindings = layer["bindings"].as_object().unwrap_or(&empty);
        let is_bound = |name: &str| bindings.contains_key(name);
        let kind = text(layer, "kind");
        let is_text = kind == "text";
        let kind = match (kind, text(layer, "component")) {
            ("rectangle", _) => "rect".to_owned(),
            (kind, "") => kind.to_owned(),
            (kind, component) => format!("{kind} {component}"),
        };
        let mut parts = place(&mut props, parent, is_text, shown.sizes);
        let mut add = |name: &str, text: String| parts.push((name.to_owned(), text));

        let mut look = vec![];
        let is_shape = matches!(&*kind, "rect" | "ellipse" | "star" | "polygon" | "text");
        let also = layer["also"].as_array().into_iter().flatten();
        let mut also: Vec<_> = also.filter_map(Value::as_str).map(str::to_owned).collect();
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
            Some(size)
                if weight == "400"
                    && number_of(&word(&size)).is_some_and(|size| is_weight(&size)) =>
            {
                look.push(format!("font_size={}", word(&size)));
            }
            Some(size) if weight == "400" => look.push(word(&size)),
            Some(size) => look.push(format!("{}/{weight}", word(&size))),
            None => {}
        }
        if let Some(font) = props.remove("font").filter(|font| font != "Inter") {
            look.push(format!("font={}", word(&font)));
        }
        if let Some(spacing) = props.remove("letter_spacing") {
            look.push(format!("{}%", word(&spacing)));
        }
        look.extend(self.stroke(&mut props));
        if !look.is_empty() {
            add("look", look.join(" "));
        }
        for (name, value) in self.edges(&mut props) {
            add(&name, format!("{name}={value}"));
        }

        // Without a gap, unless a grid has others.
        if props.get("gap").and_then(Value::as_f64) == Some(0.0)
            && props.get("layout").is_none_or(|layout| layout != "grid")
        {
            props.remove("gap");
        }
        if props
            .get("row_gap")
            .is_some_and(|gap| props.get("gap") == Some(gap))
        {
            props.remove("row_gap");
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
            add(
                name,
                match value {
                    Value::Bool(true) => name.clone(),
                    value => format!("{name}={}", word(value)),
                },
            );
        }
        for (property, variable) in bindings {
            if property != "fill" && property != "stroke" {
                let variable = self.variable(variable.as_str().unwrap_or_default());
                add(property, format!("{property}={variable}"));
            }
        }
        for (name, value) in layer["values"].as_object().unwrap_or(&empty) {
            // Such a property could also be one of the layer itself.
            let shown = match is_taken(name) {
                true => format!("\"{name}\""),
                false => quoted(name),
            };
            let value = match value.as_str() {
                Some(text @ ("true" | "false")) => format!("\"{text}\""),
                _ => word(value),
            };
            add(&format!("value {name}"), format!("{shown}={value}"));
        }
        for mode in modes(layer) {
            let collection = mode.split(':').next().unwrap_or_default().to_owned();
            add(&collection, mode);
        }
        also.extend(self.properties(text(layer, "id")));
        if !also.is_empty() {
            add("also", format!("({})", also.join("; ")));
        }
        if let Some(count) = layer["child_count"].as_u64() {
            add("inside", format!("({count} children)"));
        }
        match content {
            Some(content) => {
                let start = name.strip_suffix('…').unwrap_or(name);
                if !name.is_empty() && !content.starts_with(start) {
                    add("name", format!("name={}", quoted(name)));
                }
                add("tail", escaped(content));
            }
            None if !name.is_empty() => add("tail", escaped(name)),
            None => {}
        }
        Layer {
            id: self.id(text(layer, "id")),
            kind,
            parts,
            links: vec![],
            inside: vec![],
        }
    }

    /// `text=Label` if this property of the component changes the layer.
    fn properties(&self, id: &str) -> Vec<String> {
        let id = ids::read_layer(id).filter(|id| !self.document.is_inside_instance(*id));
        let Some((id, node)) = id.and_then(|id| Some((id, self.document.node(id)?))) else {
            return vec![];
        };
        let all = node.links.iter().filter_map(|(kind, link)| {
            let mut around = self.document.with_parents(id);
            let property = around.find_map(|id| {
                let mut all = self.document.properties(id).iter();
                all.find(|property| property.id == *link)
            })?;
            let kind = match kind {
                PropertyKind::Text => "text",
                PropertyKind::Visible => "visible",
                PropertyKind::Component => "component",
            };
            Some(format!("{kind}={}", quoted(&property.name)))
        });
        all.collect()
    }

    fn stroke(&self, props: &mut Fields) -> Option<String> {
        let width = props.remove("stroke_width");
        let position = props.remove("stroke_position");
        let Some(stroke) = props.remove("stroke") else {
            return width.map(|width| format!("stroke_width={}", word(&width)));
        };
        let mut stroke = self.color(stroke.as_str().unwrap_or_default());
        let width = width.unwrap_or_else(|| 1.into());
        if width.as_f64() != Some(1.0) || position.is_some() {
            stroke += &format!(",{}", word(&width));
        }
        if let Some(position) = &position {
            stroke += &format!(",{}", word(position));
        }
        Some(format!("stroke={stroke}"))
    }

    /// Effects and padding.
    fn edges(&self, props: &mut Fields) -> Vec<(String, String)> {
        let mut all = vec![];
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
            let value = if kind == "mask_fade" {
                let format_axis = |axis: &str, stops: &Value| {
                    let list = stops.as_array()?;
                    if list.is_empty() {
                        return None;
                    }
                    let items: Vec<_> = list
                        .iter()
                        .map(|stop| {
                            let offset = stop["offset"].as_f64().unwrap_or(0.0) * 100.0;
                            let offset = word(&Value::from(offset));
                            format!("{offset}%@{}", word(&stop["alpha"]))
                        })
                        .collect();
                    Some(format!("{axis}:{}", items.join(",")))
                };
                let parts: Vec<_> = [
                    format_axis("x", &effect["x"]),
                    format_axis("y", &effect["y"]),
                ]
                .into_iter()
                .flatten()
                .collect();
                if parts.is_empty() {
                    continue;
                }
                parts.join(";")
            } else {
                match effect["color"].as_str() {
                    Some(color) => {
                        let numbers =
                            ["x", "y", "blur", "spread"].map(|name| match &effect[name] {
                                Value::Null => "0".to_owned(),
                                value => word(value),
                            });
                        format!("{},{}", numbers.join(","), self.color(color))
                    }
                    None => word(&effect["blur"]),
                }
            };
            match kinds.iter_mut().find(|(other, _)| *other == kind) {
                Some((_, values)) => values.push(value),
                None => kinds.push((kind, vec![value])),
            }
        }
        let effects = kinds.into_iter();
        all.extend(effects.map(|(kind, values)| (kind.to_owned(), values.join(";"))));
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
            all.push(("padding".to_owned(), short.join(",")));
        }
        all
    }

    /// A layer or a page with everything in it.
    pub fn tree(&self, design: &Design, root: &Value, skip: usize, shown: Shown) -> String {
        fold::tree(&self.with_inside(design, root, None, skip, shown))
    }

    fn with_inside(
        &self,
        design: &Design,
        layer: &Value,
        parent: Option<&Value>,
        skip: usize,
        shown: Shown,
    ) -> Layer {
        let mut new = self.layer(layer, parent, shown);
        if parent.is_some() && !shown.paths && is_drawing(layer) {
            let about = match &paths(layer)[..] {
                [path] => {
                    let path = self.layer(path, Some(layer), shown);
                    format!("(path {} {})", path.id, path.part("look"))
                }
                paths => format!("({} paths)", paths.len()),
            };
            new.parts.push(("inside".to_owned(), about));
            return new;
        }
        let interactions = layer["interactions"].as_array().into_iter().flatten();
        new.links = interactions.map(|one| self.interaction(one)).collect();
        // Its layers are those of the component. Whoever asks for one instance sees all of them.
        if parent.is_some() && layer["component"].is_string() {
            self.fold_instance(design, layer, &mut new, shown);
            return new;
        }
        let children = layer["children"].as_array().map_or(&[][..], |all| all);
        for child in children {
            let child = self.with_inside(design, child, Some(layer), 0, shown);
            new.inside.push(child);
        }
        if layer["next"].is_string() {
            let end = skip + children.len();
            let of = match parent {
                Some(_) => format!("tree {} ", new.id),
                None => String::new(),
            };
            new.inside
                .push(Layer::note(format!("more: {of}skip={end}")));
        }
        new
    }

    /// Leaves only what is different from the component, or not said by the properties.
    fn fold_instance(&self, design: &Design, layer: &Value, new: &mut Layer, shown: Shown) {
        const DEPTH: u32 = 12;
        let read = |id: &str| read::layers(design, Some(id), DEPTH, 0, false);
        let both = (read(text(layer, "id")), read(text(layer, "component")));
        let (Ok(instance), Ok(component)) = both else {
            return;
        };
        let is_own = |name: &str| {
            matches!(
                name,
                "place" | "size" | "w" | "h" | "name" | "tail" | "inside" | "also"
            ) || name.starts_with("value ")
        };
        let same = self.layer(&component, None, shown);
        for (name, text) in &same.parts {
            if is_own(name) {
                continue;
            }
            match new.parts.iter().position(|(other, _)| other == name) {
                Some(at) if new.parts[at].1 == *text => {
                    new.parts.remove(at);
                }
                Some(_) => {}
                None => new.parts.push((name.clone(), nothing(name))),
            }
        }
        new.parts.retain(|(name, _)| name != "inside");
        let values = layer["values"].as_object().into_iter().flatten();
        let values: Vec<_> = values.map(|(_, value)| value).collect();
        self.differences(&instance, &component, &values, shown, &mut new.inside);
        if is_cut(&instance) {
            let text = format!("only partly compared, see tree {}", new.id);
            new.inside.push(Layer::note(text));
        }
    }

    fn differences(
        &self,
        instance: &Value,
        component: &Value,
        values: &[&Value],
        shown: Shown,
        found: &mut Vec<Layer>,
    ) {
        let [own, originals] = [instance, component]
            .map(|layer| layer["children"].as_array().map_or(&[][..], |all| all));
        for (own_layer, original) in own.iter().zip(originals) {
            let mut new = self.layer(own_layer, Some(instance), shown);
            let old = self.layer(original, Some(component), shown);
            let has =
                |layer: &Layer, name: &str| layer.parts.iter().any(|(other, _)| other == name);
            // Which one is said by the instance.
            let is_value = |name: &str| match name {
                "tail" => values.contains(&&own_layer["props"]["text"]),
                "visible" => {
                    let visible = own_layer["props"].get("visible");
                    values.contains(&visible.unwrap_or(&Value::Bool(true)))
                }
                _ => false,
            };
            let is_same_name = own_layer["props"]["name"] == original["props"]["name"];
            let gone = old.parts.iter().filter(|(name, _)| {
                !has(&new, name) && !is_value(name) && !matches!(&**name, "name" | "also")
            });
            let gone: Vec<_> = gone
                .map(|(name, _)| (name.clone(), nothing(name)))
                .collect();
            new.parts.retain(|(name, text)| {
                old.part(name) != text && !is_value(name) && !(name == "name" && is_same_name)
            });
            new.parts.extend(gone);
            if !new.parts.is_empty() {
                new.kind.clear();
                found.push(new);
            }
            self.differences(own_layer, original, values, shown, found);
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
            match easing.as_object().and_then(|all| all.iter().next()) {
                Some((kind, numbers)) => words.push(format!("easing={kind}({})", word(numbers))),
                // As without the word.
                None if easing == "in_out" => {}
                None => words.push(format!("easing={}", easing.as_str().unwrap_or_default())),
            }
        }
        words.join(" ")
    }
}

/// What a script says to take back a property.
fn nothing(name: &str) -> String {
    match name {
        "look" => "none".to_owned(),
        "visible" | "locked" => format!("{name}=true"),
        _ => format!("{name}=none"),
    }
}

/// The place and the size. A layer in a layout has no place of its own. Without a width or a
/// height, it follows from the content, as in a script.
fn place(
    props: &mut Fields,
    parent: Option<&Value>,
    is_text: bool,
    with_sizes: bool,
) -> Vec<(String, String)> {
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
    let layout = props.get("layout").and_then(Value::as_str);
    let can_hug = is_text || layout.is_some_and(|name| name != "none");
    let mut parts = vec![];
    let mut add = |name: &str, text: String| parts.push((name.to_owned(), text));
    if modes.iter().all(Option::is_none) {
        add(
            "place",
            match is_arranged {
                true => format!("{width}x{height}"),
                false => format!("{x},{y},{width},{height}"),
            },
        );
        return parts;
    }
    if !is_arranged {
        add("place", format!("{x},{y}"));
    }
    if with_sizes {
        add("size", format!("({width}x{height})"));
    }
    for (name, mode, size) in [("w", &modes[0], width), ("h", &modes[1], height)] {
        match mode.as_deref() {
            Some("hug") if can_hug => {}
            Some(mode) => add(name, format!("{name}={mode}")),
            None => add(name, format!("{name}={size}")),
        }
    }
    parts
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

fn paths(layer: &Value) -> Vec<&Value> {
    if text(layer, "kind") == "path" {
        return vec![layer];
    }
    let children = layer["children"].as_array().into_iter().flatten();
    children.flat_map(paths).collect()
}

/// Whether some of the layers are missing because there are too many.
fn is_cut(layer: &Value) -> bool {
    let children = layer["children"].as_array();
    layer["next"].is_string()
        || !layer["child_count"].is_null()
        || children.is_some_and(|all| all.iter().any(is_cut))
}
