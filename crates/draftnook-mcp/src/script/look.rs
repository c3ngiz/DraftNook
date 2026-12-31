//! The tool `look`: questions about the design, and short answers.

use std::collections::BTreeSet;

use draftnook_doc::{Color, NodeId};
use serde_json::{Value, json};

use super::help;
use super::lines::{Writer, modes, number, others, text};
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
        match one(design, line.trim()) {
            Ok((text, picture)) => {
                texts.push(text);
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

    fn check_options(&self) -> Read<()> {
        match self.options.first() {
            Some((name, _)) => Err(format!("unknown option {}", start(name)).into()),
            None => Ok(()),
        }
    }
}

type Seen = (String, Option<Vec<u8>>);

/// Also for the lines of a script that only look.
pub(super) fn one(design: &Design, line: &str) -> Read<Seen> {
    let query = line.split(' ').next().unwrap_or_default();
    if query == "find" {
        return Ok((layers(design, line)?, None));
    }
    let mut question = Question::read(line)?;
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
        "tree" => {
            let depth = question.take_number("depth")?.unwrap_or(2);
            let paths = question.take_word("paths");
            let layers = read::layers(design, question.place()?, depth, skip, false)?;
            writer.tree(&layers, skip, paths)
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
            let topic = question.place()?.unwrap_or_default();
            help::topic(topic).map_or_else(help::topics, str::to_owned)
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
    let lines = list(&found["items"], |problem| {
        if problem["problem"] != "color_without_variable" {
            return describe_problem(problem);
        }
        if let Some(count) = problem["colors"].as_u64() {
            let id = id.map(|id| format!("{id} ")).unwrap_or_default();
            return format!("{count} colors without a variable (list: check {id}colors)");
        }
        let layers = problem["layers"].as_array().into_iter().flatten();
        let layers: Vec<_> = layers.filter_map(Value::as_str).collect();
        let color = writer.color(text(problem, "color"));
        let count = &problem["count"];
        format!("{color} without variable x{count}: {}", layers.join(" "))
    });
    Ok(or(lines, "no problems") + &more(&found, skip))
}

fn describe_problem(problem: &Value) -> String {
    let (id, name) = (text(problem, "id"), text(problem, "name"));
    if problem["problem"] == "low_contrast" {
        let (contrast, needed) = (text(problem, "contrast"), text(problem, "needed"));
        return format!("{id} contrast {contrast} needs {needed} : {name}");
    }
    let mut rest = problem.as_object().cloned().unwrap_or_default();
    rest.retain(|field, _| !matches!(field.as_str(), "problem" | "id" | "name"));
    let kind = text(problem, "problem");
    format!("{id} {kind}{} : {name}", others(&rest))
}

/// What is wrong with these layers after a script. Colors without a variable are no mistake
/// while somebody is still working.
pub(super) fn new_problems(design: &Design, layers: &BTreeSet<NodeId>) -> Vec<String> {
    /// A script that touches more than this is checked in its first parts only.
    const MAX_PLACES: usize = 12;
    const MAX_LINES: usize = 20;
    let document = design.editor.document();
    let is_top = |id: &&NodeId| {
        let mut around = document.with_parents(**id).skip(1);
        !around.any(|id| layers.contains(&id))
    };
    let mut lines: Vec<String> = vec![];
    for id in layers.iter().filter(is_top).take(MAX_PLACES) {
        let wanted = request(json!({ "id": ids::layer(*id) }));
        let found = wanted.and_then(|wanted| check::check(design, &wanted, false));
        // Too many layers to check them after each script.
        let Ok(found) = found else { continue };
        for problem in found["items"].as_array().into_iter().flatten() {
            let line = describe_problem(problem);
            if problem["problem"] != "color_without_variable" && !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    if lines.len() > MAX_LINES {
        let rest = lines.len() - MAX_LINES;
        lines.truncate(MAX_LINES);
        lines.push(format!("and {rest} more problems (list: check ID)"));
    }
    lines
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
    let (png, about) = screenshot::png(design, question.place()?, area.transpose()?, scale)?;
    let numbers = about["area"].as_array().into_iter().flatten();
    let numbers = numbers.map(|side| number(side.as_f64().unwrap_or_default()));
    let numbers: Vec<_> = numbers.collect();
    let scale = number(about["scale"].as_f64().unwrap_or_default());
    let text = format!("shot {} scale {scale}", numbers.join(","));
    Ok((text, Some(png)))
}

/// `find WORDS`, and with properties `find #132E45 in=12`.
fn layers(design: &Design, line: &str) -> Read<String> {
    let mut question = Question::read(line)?;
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
    if !texts.is_empty() {
        let texts: Vec<_> = texts.iter().map(|text| plain(text)).collect();
        wanted["text"] = texts.join(" ").into();
    }
    let mut wanted: search::FindLayers = request(wanted)?;
    if !looks.is_empty() {
        let look = Look::read(design, &looks)?;
        let document = design.editor.document();
        let all = document.nodes().map(|(id, _)| id);
        wanted.among = Some(all.filter(|id| look.fits(design, *id)).collect());
    }
    let found = search::layers(design, &wanted)?;
    let items = found["items"].as_array().map_or(&[][..], |all| all);
    let pages: BTreeSet<_> = items.iter().map(|layer| text(layer, "page")).collect();
    let lines = list(&found["items"], |layer| {
        let mut words = vec![text(layer, "id").to_owned()];
        words.push(text(layer, "kind").replace("rectangle", "rect"));
        words.extend(
            layer["parent"]
                .as_str()
                .map(|parent| format!("in {parent}")),
        );
        words.extend((pages.len() > 1).then(|| text(layer, "page").to_owned()));
        words.push(format!(": {}", text(layer, "name")));
        let says = layer["text"].as_str().filter(|says| *says != layer["name"]);
        words.extend(says.map(|says| format!("= {}", super::parse::escaped(says))));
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

    /// Where the color is: `fill`, `stroke` or both.
    pub fn places(&self, design: &Design, id: NodeId) -> Vec<&'static str> {
        self.places_in(&shown(design, id))
    }

    fn places_in(&self, props: &Value) -> Vec<&'static str> {
        let has_color = |name: &&str| {
            let shown = props[*name].as_str().map(full);
            shown.is_some() && shown == self.color
        };
        ["fill", "stroke"].into_iter().filter(has_color).collect()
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

fn shown(design: &Design, id: NodeId) -> Value {
    let node = design.editor.document().measured(id);
    let props = node.map(|node| serde_json::to_value(Props::of(&node, true)));
    props.and_then(Result::ok).unwrap_or_default()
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
