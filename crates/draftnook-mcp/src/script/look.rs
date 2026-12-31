//! The tool `look`: questions about the design, and short answers.

use std::collections::BTreeSet;

use draftnook_doc::{Color, Node, NodeId, VariableValue};
use serde_json::{Map, Value, json};

use super::help;
use super::lines::{Shown, Writer, modes, number, others, ranges, text};
use super::parse::{Read, plain, quoted, split, words};
use super::props::{Context, Keys, Styles, Words, find_variable, numbers};
use super::{Answer, request, without_tools};
use crate::props::Props;
use crate::queue::Design;
use crate::read::{self, start};
use crate::{check, export, ids, screenshot, search, styles, variables};

/// Answers each line of `questions`. An error does not stop the others.
pub(crate) fn look(design: &Design, questions: &str) -> Answer {
    let mut answer = Answer::default();
    let mut texts = vec![];
    for line in questions.lines().filter(|line| !line.trim().is_empty()) {
        match one(design, line.trim(), &Keys::default()) {
            Ok((text, picture)) => {
                // Several words can have the same help.
                let is_new = !text.is_empty() && !texts.contains(&text);
                texts.extend(is_new.then_some(text));
                answer.pictures.extend(picture);
            }
            Err(fault) => {
                answer.is_error = true;
                texts.push(format!("error: {}", without_tools(&fault.text)));
            }
        }
    }
    answer.text = texts.join("\n");
    answer
}

/// The words of a question: `tree 12 depth=3` has one place and one option.
struct Question {
    places: Vec<String>,
    options: Vec<(String, String)>,
}

impl Question {
    fn read(line: &str) -> Read<Self> {
        let mut places = vec![];
        let mut options = vec![];
        for word in words(line)?.into_iter().skip(1) {
            let parts = split(&word, '=');
            match parts.len() {
                1 => places.push(word),
                _ => options.push((parts[0].to_owned(), word[parts[0].len() + 1..].to_owned())),
            }
        }
        Ok(Self { places, options })
    }

    fn take(&mut self, name: &str) -> Option<String> {
        let index = self.options.iter().position(|(other, _)| other == name)?;
        Some(plain(&self.options.remove(index).1))
    }

    fn take_number<T: std::str::FromStr>(&mut self, name: &str) -> Read<Option<T>> {
        let value = self.take(name).map(|value| {
            let read = value.parse::<T>();
            read.map_err(|_| format!("{name}={value}: use a number"))
        });
        Ok(value.transpose()?)
    }

    /// Takes a word like `paths` from anywhere.
    fn take_word(&mut self, name: &str) -> bool {
        let count = self.places.len();
        self.places.retain(|place| place != name);
        self.places.len() < count
    }

    /// The only place, if there is one.
    fn place(&self) -> Read<Option<&str>> {
        match &self.places[..] {
            [] => Ok(None),
            [place] => Ok(Some(place)),
            [_, other, ..] => Err(format!("cannot read \"{}\"", start(other)).into()),
        }
    }

    /// `shot Show ticket` needs no quotes, because nothing else has several words.
    fn join_name(&mut self) {
        const OWN: [&str; 3] = ["paths", "sizes", "colors"];
        let is_name = |word: &str| {
            word.starts_with(char::is_alphabetic)
                && !OWN.contains(&word)
                && ids::read_page(word).is_none()
        };
        let Some(start) = self.places.iter().position(|place| is_name(place)) else {
            return;
        };
        let rest = self.places.split_off(start);
        let is_other = |word: &String| OWN.contains(&word.as_str()) || word.contains(',');
        let (others, name): (Vec<_>, Vec<_>) = rest.into_iter().partition(is_other);
        self.places.push(format!("'{}'", name.join(" ")));
        self.places.extend(others);
    }

    fn check_options(&self) -> Read<()> {
        match self.options.first() {
            Some((name, _)) => Err(format!("unknown option {}", start(name)).into()),
            None => Ok(()),
        }
    }
}

type Seen = (String, Option<Vec<u8>>);

/// Also for the lines of a script that only look.
pub(super) fn one(design: &Design, line: &str, keys: &Keys) -> Read<Seen> {
    let query = line.split(' ').next().unwrap_or_default();
    let mut question = Question::read(line)?;
    let styles = Styles::default();
    let context = Context {
        document: design.editor.document(),
        keys,
        styles: &styles,
    };
    let is_name = |word: &str| word.starts_with(['@', '\'', '"']) || word.contains('/');
    for (option, value) in &mut question.options {
        if matches!(option.as_str(), "in" | "component") && is_name(value) {
            *value = context.id(value)?;
        }
    }
    if query == "find" {
        return Ok((layers(design, question)?, None));
    }
    if matches!(query, "tree" | "check" | "shot" | "svg" | "css") {
        question.join_name();
    }
    let is_id = |word: &str| !word.contains(',') && word.starts_with(|c: char| c.is_ascii_digit());
    let mut places = question.places.iter_mut();
    for place in places
        .by_ref()
        .filter(|place| is_name(place) || is_id(place))
    {
        *place = context.shown(place)?;
    }
    let skip = question.take_number("skip")?.unwrap_or_default();
    let writer = Writer {
        document: design.editor.document(),
    };
    let text = match query {
        "status" => format!(
            "DraftNook {} file={}",
            env!("CARGO_PKG_VERSION"),
            quoted(design.name)
        ),
        "pages" => list(&read::pages(design), |page| describe_page(&writer, page)),
        "selection" => {
            let selected = read::selection(design);
            let lines = list(&selected["items"], |layer| writer.line(layer));
            or(lines, "nothing selected")
        }
        "tree" | "outline" if question.places.is_empty() && question.options.is_empty() => {
            writer.outline(design)
        }
        "tree" if question.places.len() == 1 && question.options.is_empty() && skip == 0 => {
            writer.outline_in(design, &question.places[0])?
        }
        "tree" => {
            let depth = question.take_number("depth")?.unwrap_or(2);
            let shown = Shown {
                paths: question.take_word("paths"),
                sizes: question.take_word("sizes"),
            };
            let layers = read::layers(design, question.place()?, depth, skip, false)?;
            writer.tree(design, &layers, skip, shown)
        }
        "components" => {
            let found = read::components(design, skip);
            let lines = list(&found["items"], describe_component);
            or(lines, "none") + &more(&found, skip)
        }
        "vars" => {
            let found = read::variables(design, skip);
            or(describe_variables(&writer, &found["items"]), "none") + &more(&found, skip)
        }
        "styles" => {
            let found = styles::list(design, skip);
            let lines = list(&found["items"], |style| {
                let values = style["values"].as_object().map(others);
                let also = style["also"]
                    .as_array()
                    .map(|also| format!(" {}", json!(also)));
                format!(
                    "{} {} {}{}{}",
                    text(style, "id"),
                    text(style, "kind"),
                    quoted(text(style, "name")),
                    values.unwrap_or_default(),
                    also.unwrap_or_default()
                )
            });
            or(lines, "none") + &more(&found, skip)
        }
        "check" => {
            let lists_colors = question.take_word("colors");
            problems(design, &writer, question.place()?, skip, lists_colors)?
        }
        "shot" => return shot(design, question),
        "svg" | "css" => {
            let pictures = question
                .take("pictures")
                .is_none_or(|value| value != "false");
            let id = question
                .place()?
                .ok_or_else(|| format!("use: {query} ID"))?;
            let wanted = json!({ "id": id, "format": query, "pictures": pictures });
            let mut found = export::layer(design, &request(wanted)?)?;
            let content = found["content"].take();
            let mut all = content.as_str().unwrap_or_default().to_owned();
            if let Some(about) = found.as_object_mut() {
                about.remove("content");
                if !about.is_empty() {
                    all += &format!("\n{}", others(about).trim());
                }
            }
            all
        }
        "help" => {
            // A topic is no layer.
            let topic = question.place()?.unwrap_or_default();
            help::topic(topic).unwrap_or_else(help::topics)
        }
        _ => {
            let text = "Use status pages selection tree find components vars styles check shot svg \
                        css help";
            return Err(format!("there is no query \"{}\". {text}", start(query)).into());
        }
    };
    question.check_options()?;
    Ok((text, None))
}

fn list(items: &Value, line: impl Fn(&Value) -> String) -> String {
    let items = items.as_array().into_iter().flatten();
    items.map(line).collect::<Vec<_>>().join("\n")
}

fn or(text: String, empty: &str) -> String {
    if text.is_empty() {
        return empty.to_owned();
    }
    text
}

/// How to get the rest of a list.
fn more(found: &Value, skip: usize) -> String {
    let count = found["items"].as_array().map_or(0, Vec::len);
    match found["next"].is_string() {
        true => format!("\nmore: skip={}", skip + count),
        false => String::new(),
    }
}

fn describe_page(writer: &Writer, page: &Value) -> String {
    let mut words = vec![text(page, "id").to_owned()];
    words.extend((page["is_shown"] == true).then(|| "shown".to_owned()));
    words.push(format!("{} layers", page["layers"]));
    words.push(writer.color(text(page, "background")));
    for flow in page["flows"].as_array().into_iter().flatten() {
        let name = quoted(text(flow, "name"));
        words.push(format!("flow {}={name}", text(flow, "screen")));
    }
    words.extend(modes(page));
    format!("{} : {}", words.join(" "), text(page, "name"))
}

fn describe_component(component: &Value) -> String {
    let mut words = vec![text(component, "id").to_owned()];
    words.push(text(component, "page").to_owned());
    for property in component["properties"].as_array().into_iter().flatten() {
        let default = match &property["default"] {
            Value::String(text) => quoted(text),
            default => default.to_string(),
        };
        let name = quoted(text(property, "name"));
        words.push(format!("{name}:{}={default}", text(property, "kind")));
    }
    let set = component["variant_of"].as_str();
    words.extend(set.map(|set| format!("variant of {}", quoted(set))));
    let mut line = format!("{} : {}", words.join(" "), text(component, "name"));
    if let Some(description) = component["description"].as_str() {
        line += &format!(" - {description}");
    }
    line
}

/// Each collection with its modes, and below it its variables with one value for each mode.
fn describe_variables(writer: &Writer, variables: &Value) -> String {
    let mut lines = vec![];
    let mut collection = None;
    for variable in variables.as_array().into_iter().flatten() {
        let values = variable["values"].as_object().into_iter().flatten();
        let values: Vec<_> = values.collect();
        if collection != variable["collection"].as_str() {
            collection = variable["collection"].as_str();
            let modes: Vec<_> = values.iter().map(|(mode, _)| quoted(mode)).collect();
            let name = quoted(collection.unwrap_or_default());
            lines.push(format!("{name} {}", modes.join(",")));
        }
        let is_color = variable["kind"] == "color";
        let values = values.iter().map(|(_, value)| match value {
            Value::String(color) if is_color => writer.color(color),
            Value::String(text) => quoted(text),
            Value::Number(value) => value.as_f64().unwrap_or_default().to_string(),
            Value::Object(alias) => writer.variable(
                alias
                    .get("alias")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ),
            value => value.to_string(),
        });
        let values: Vec<_> = values.collect();
        let name = quoted(text(variable, "name"));
        lines.push(format!(
            " {} {name} {}",
            text(variable, "id"),
            values.join("|")
        ));
    }
    lines.join("\n")
}

fn problems(
    design: &Design,
    writer: &Writer,
    id: Option<&str>,
    skip: usize,
    lists_colors: bool,
) -> Read<String> {
    let wanted = request(json!({ "id": id, "skip": skip }))?;
    let found = check::check(design, &wanted, lists_colors)?;
    let items = found["items"].as_array().map_or(&[][..], |all| all);
    let is_color = |problem: &&Value| problem["problem"] == "color_without_variable";
    let (colors, others): (Vec<_>, Vec<_>) = items.iter().partition(is_color);
    let mut lines = describe_problems(writer, &others);
    if let Some(count) = colors.first().and_then(|first| first["colors"].as_u64()) {
        let id = id.map(|id| format!("{id} ")).unwrap_or_default();
        lines.push(format!(
            "{count} colors without a variable (check {id}colors)"
        ));
    } else if !colors.is_empty() {
        lines.push("colors without a variable:".to_owned());
        lines.push(describe_colors(design, writer, &colors));
    }
    Ok(or(lines.join("\n"), "no problems") + &more(&found, skip))
}

/// `#132E45 x17 = $ink`, where a variable has the same value.
fn describe_colors(design: &Design, writer: &Writer, colors: &[&Value]) -> String {
    let all = design.editor.document().collections().iter();
    let variables: Vec<_> = all.flat_map(|all| &all.variables).collect();
    let mut same = vec![];
    let mut others = vec![];
    for color in colors {
        let layers = color["layers"].as_array().into_iter().flatten();
        let layers: Vec<_> = layers
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let mut line = writer.color(text(color, "color"));
        let count = color["count"].as_u64().unwrap_or_default() as usize;
        line += &match count == layers.len() && count < 3 {
            true => format!(" {}", ranges(&layers)),
            false => format!(" x{count}"),
        };
        let value = text(color, "color");
        let variable = variables.iter().find(|variable| {
            let mut values = variable.values.values();
            values.any(|other| matches!(other, VariableValue::Color(c) if c.to_string() == value))
        });
        match variable {
            Some(variable) => {
                let name = writer.variable(&ids::variable(variable.id));
                same.push(format!("{line} = {name}"));
            }
            None => others.push(line),
        }
    }
    let lines = [same.join(", "), others.join(", ")];
    let lines = lines.into_iter().filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

/// One line for each kind of problem.
fn describe_problems(writer: &Writer, problems: &[&Value]) -> Vec<String> {
    // The same problem, with the layers that have it.
    let mut others: Vec<(String, Vec<&Value>)> = vec![];
    // For large texts, less is enough.
    let mut weak: Vec<(String, Vec<String>)> = vec![];
    for problem in problems {
        if problem["problem"] != "low_contrast" {
            let kind = describe_kind(problem);
            match others.iter_mut().find(|(other, _)| *other == kind) {
                Some((_, all)) => all.push(problem),
                None => others.push((kind, vec![problem])),
            }
            continue;
        }
        let about = |field| text(problem, field).trim_end_matches(".0").to_owned();
        let limits = format!("{}<{}", about("contrast"), about("needed"));
        // The same layer of a component in several instances is one problem.
        let part = |id: &str| id.split_once('/').map(|(_, part)| part.to_owned());
        let known = |ids: &[String], id: &str| {
            let part_of = part(id);
            let mut parts = ids
                .iter()
                .map(|other| part(other).unwrap_or_else(|| other.clone()));
            part_of.is_some_and(|part| parts.any(|other| other == part))
        };
        let id = writer.id(text(problem, "id"));
        match weak.iter_mut().find(|(other, _)| *other == limits) {
            Some((_, ids)) if known(ids, &id) => {}
            Some((_, ids)) => ids.push(id),
            None => weak.push((limits, vec![id])),
        }
    }
    let id = |problem: &Value| writer.id(text(problem, "id"));
    let others = others.into_iter().map(|(kind, all)| match all[..] {
        [one] => format!("{} {kind} : {}", id(one), text(one, "name")),
        _ => {
            let ids: Vec<_> = all.iter().map(|problem| id(problem)).collect();
            format!("{} {kind}", ranges(&ids))
        }
    });
    let mut lines: Vec<_> = others.collect();
    if !weak.is_empty() {
        let weak = weak.into_iter().map(|(limits, mut ids)| {
            ids.sort_by_key(|id| id.parse::<u64>().ok());
            format!("{} {limits}", ranges(&ids))
        });
        let weak: Vec<_> = weak.collect();
        lines.insert(0, format!("low contrast: {}", weak.join(", ")));
    }
    lines
}

/// What it is, without the layer.
fn describe_kind(problem: &Value) -> String {
    let mut rest = problem.as_object().cloned().unwrap_or_default();
    rest.retain(|field, _| !matches!(field.as_str(), "problem" | "id" | "name"));
    format!("{}{}", text(problem, "problem"), others(&rest))
}

/// What is wrong with these layers after a script. Colors without a variable are no mistake
/// while somebody is still working. Those in `linked` only got interactions.
pub(super) fn new_problems(
    design: &Design,
    layers: &BTreeSet<NodeId>,
    linked: &BTreeSet<NodeId>,
) -> Vec<String> {
    /// A script that touches more than this is checked in its first parts only.
    const MAX_PLACES: usize = 12;
    const MAX_PROBLEMS: usize = 40;
    let document = design.editor.document();
    let mut found: Vec<Value> = vec![];
    for (all, only_links) in [(layers, false), (linked, true)] {
        let is_top = |id: &&NodeId| {
            let mut around = document.with_parents(**id).skip(1);
            !around.any(|id| all.contains(&id))
        };
        for id in all.iter().filter(is_top).take(MAX_PLACES) {
            let wanted = request(json!({ "id": ids::layer(*id) }));
            let new = wanted.and_then(|wanted| check::check(design, &wanted, false));
            // Too many layers to check them after each script.
            let Ok(new) = new else { continue };
            for problem in new["items"].as_array().into_iter().flatten() {
                let is_link = problem["problem"] == "link_without_target";
                let is_wanted = problem["problem"] != "color_without_variable"
                    && (is_link || !only_links)
                    && !found.contains(problem);
                found.extend(is_wanted.then(|| problem.clone()));
            }
        }
    }
    let rest = found.len().saturating_sub(MAX_PROBLEMS);
    found.truncate(MAX_PROBLEMS);
    let writer = Writer { document };
    let mut lines = describe_problems(&writer, &found.iter().collect::<Vec<_>>());
    if rest > 0 {
        lines.push(format!("and {rest} more problems (check ID)"));
    }
    lines
}

/// The layers that a script has changed, with a little around them.
pub(super) fn shot_of(design: &Design, layers: &[String]) -> Read<Seen> {
    let layers = layers.iter().filter_map(|id| read::find(design, id).ok());
    let (png, about) = screenshot::changes(design, &layers.collect())?;
    Ok((describe_shot(&about), Some(png)))
}

/// Only what is not as expected: a picture without a word is complete and in full size.
fn describe_shot(about: &Value) -> String {
    let scale = about["scale"].as_f64().unwrap_or(1.0);
    match scale < 1.0 {
        true => format!("scale {}", number(scale)),
        false => String::new(),
    }
}

fn shot(design: &Design, mut question: Question) -> Read<Seen> {
    let scale = question.take_number("scale")?;
    question.check_options()?;
    let area = question.places.iter().position(|place| place.contains(','));
    let area = area.map(|index| question.places.remove(index));
    let area = area.map(|area| {
        let read = numbers(&area).unwrap_or_default();
        let read: Vec<_> = read.iter().filter_map(Value::as_f64).collect();
        <[f64; 4]>::try_from(read).map_err(|_| format!("{area}: use x,y,width,height"))
    });
    let limit = screenshot::Limit::Patches;
    let area = area.transpose()?;
    let (png, about) = screenshot::png(design, question.place()?, area, scale, limit)?;
    Ok((describe_shot(&about), Some(png)))
}

/// `find WORDS`, and with properties `find #132E45 in=12`.
fn layers(design: &Design, mut question: Question) -> Read<String> {
    let skip: usize = question.take_number("skip")?.unwrap_or_default();
    let mut wanted = json!({ "skip": skip });
    for (option, field) in [
        ("name", "name"),
        ("text", "text"),
        ("kind", "kind"),
        ("component", "component"),
        ("variable", "variable"),
        ("in", "parent"),
        ("page", "page"),
    ] {
        if let Some(value) = question.take(option) {
            wanted[field] = value.into();
        }
    }
    if wanted["kind"] == "rect" {
        wanted["kind"] = "rectangle".into();
    }
    if let Some(name) = text(&wanted, "variable").strip_prefix('$') {
        wanted["variable"] = find_variable(design.editor.document(), name)?.into();
    }
    let options = question.options.iter();
    let mut looks: Vec<_> = options
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    let (colors, texts): (Vec<_>, Vec<_>) = question
        .places
        .into_iter()
        .partition(|place| place.starts_with(['#', '$']));
    looks.extend(colors);
    let mut words = String::new();
    if !texts.is_empty() {
        words = texts
            .iter()
            .map(|text| plain(text))
            .collect::<Vec<_>>()
            .join(" ");
    }
    let mut wanted: search::FindLayers = request(wanted)?;
    let document = design.editor.document();
    if !looks.is_empty() || !words.is_empty() {
        let look = Look::read(design, &looks)?;
        let words = words.to_lowercase();
        wanted.in_instances = !words.is_empty();
        // In a text, or in a name. Names in an instance are those of its component.
        let says = |id: NodeId, node: &Node| {
            let contents = node.kind.texts();
            let mut contents = contents.iter().map(|content| &content.text);
            words.is_empty()
                || !document.is_inside_instance(id) && node.name.to_lowercase().contains(&words)
                || contents.any(|text| text.to_lowercase().contains(&words))
        };
        let all = document.nodes().filter(|(id, node)| says(*id, node));
        let all = all
            .map(|(id, _)| id)
            .filter(|id| looks.is_empty() || look.fits(design, *id));
        wanted.among = Some(all.collect());
    }
    let writer = Writer { document };
    let found = search::layers(design, &wanted)?;
    let items = found["items"].as_array().map_or(&[][..], |all| all);
    let pages: BTreeSet<_> = items.iter().map(|layer| text(layer, "page")).collect();
    let lines = list(&found["items"], |layer| {
        let mut words = vec![writer.id(text(layer, "id"))];
        words.push(text(layer, "kind").replace("rectangle", "rect"));
        words.extend(
            layer["parent"]
                .as_str()
                .map(|parent| format!("in {}", writer.id(parent))),
        );
        words.extend((pages.len() > 1).then(|| text(layer, "page").to_owned()));
        let name = text(layer, "name");
        let says = layer["text"].as_str().filter(|says| *says != name);
        words.push(match says {
            Some(says) => format!("name={} : {}", quoted(name), super::parse::escaped(says)),
            None => format!(": {name}"),
        });
        words.join(" ")
    });
    Ok(or(lines, "nothing found") + &more(&found, skip))
}

/// A combination of properties to look for.
pub(super) struct Look {
    /// A color alone can be a fill or a stroke.
    color: Option<String>,
    words: Words,
}

impl Look {
    pub fn read(design: &Design, looks: &[String]) -> Read<Self> {
        let (keys, styles) = (Keys::default(), Styles::default());
        let context = Context {
            document: design.editor.document(),
            keys: &keys,
            styles: &styles,
        };
        let color = looks.iter().find(|look| look.starts_with(['#', '$']));
        let color = color.map(|color| context.color(color)).transpose()?;
        let looks: Vec<_> = looks
            .iter()
            .filter(|look| !look.starts_with(['#', '$']))
            .cloned()
            .collect();
        let words = context.read(&looks)?;
        words.check_no_values()?;
        Ok(Self {
            color: color.map(|color| full(&color)),
            words,
        })
    }

    pub fn is_color(&self) -> bool {
        self.color.is_some()
    }

    pub fn fits(&self, design: &Design, id: NodeId) -> bool {
        let props = shown(design, id);
        (self.color.is_none() || !self.places_in(&props).is_empty())
            && self.fits_words(design, id, &props)
    }

    /// The properties with the color, and with `new` in its place. Also in gradients and shadows.
    pub fn recolored(&self, design: &Design, id: NodeId, new: &str) -> Map<String, Value> {
        let mut props = shown(design, id);
        let places = self.places_in(&props);
        let changed = places.into_iter().map(|name| {
            let mut value = props[name].take();
            if let Some(old) = &self.color {
                recolor(&mut value, old, new);
            }
            (name.to_owned(), value)
        });
        changed.collect()
    }

    fn places_in(&self, props: &Value) -> Vec<&'static str> {
        let has_color = |name: &&str| {
            let old = self.color.as_deref();
            old.is_some_and(|old| recolor(&mut props[*name].clone(), old, old))
        };
        ["fill", "stroke", "effects"]
            .into_iter()
            .filter(has_color)
            .collect()
    }

    fn fits_words(&self, design: &Design, id: NodeId, props: &Value) -> bool {
        let document = design.editor.document();
        let Some(node) = document.node(id) else {
            return false;
        };
        let bindings = variables::bindings(document, node);
        let modes = read::modes(document, &node.modes);
        let mut wanted = self.words.props.iter();
        wanted.all(|(name, value)| is_same(&props[name], value))
            && self.words.bindings.iter().all(|(name, variable)| {
                bindings.get(name).and_then(Value::as_str) == variable.as_deref()
            })
            && self
                .words
                .modes
                .iter()
                .all(|(collection, mode)| modes[collection.as_str()].as_str() == mode.as_deref())
    }
}

pub(super) fn shown(design: &Design, id: NodeId) -> Value {
    let node = design.editor.document().measured(id);
    let props = node.map(|node| serde_json::to_value(Props::of(&node, true)));
    props.and_then(Result::ok).unwrap_or_default()
}

/// Replaces each place with the color. Whether there was one.
fn recolor(value: &mut Value, old: &str, new: &str) -> bool {
    let inside: Vec<&mut Value> = match value {
        Value::String(text) if full(text) == old => {
            *text = new.to_owned();
            return true;
        }
        Value::Array(all) => all.iter_mut().collect(),
        Value::Object(all) => all.values_mut().collect(),
        _ => vec![],
    };
    let mut found = false;
    for value in inside {
        found |= recolor(value, old, new);
    }
    found
}

/// `#fff` in a request is the same as `#FFFFFFFF` in a layer.
fn full(color: &str) -> String {
    Color::from_web(color).map_or_else(|| color.to_owned(), |color| color.to_string())
}

fn is_same(shown: &Value, wanted: &Value) -> bool {
    match (shown, wanted) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::String(a), Value::String(b)) => full(a) == full(b),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => b
            .iter()
            .all(|(name, b)| a.get(name).is_some_and(|a| is_same(a, b))),
        (a, b) => a == b,
    }
}
