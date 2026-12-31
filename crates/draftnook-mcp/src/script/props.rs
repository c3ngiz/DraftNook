//! The words of a line as properties: `0,0,360,200 #FFF radius=12` is the place, the size, the
//! fill and the radius of a layer.

use std::collections::BTreeMap;

use draftnook_doc::Document;
use serde_json::{Map, Number, Value, json};

use super::parse::{Fault, Read, has_quotes, is_key, plain, split, unescaped};
use crate::props::Props;
use crate::{ids, read, variables};

/// What the words of one line say.
#[derive(Debug, Clone, Default)]
pub(super) struct Words {
    /// As in `Props`.
    pub props: Map<String, Value>,
    /// Properties that follow a variable, or no longer do.
    pub bindings: BTreeMap<String, Option<String>>,
    /// The mode of each collection.
    pub modes: Vec<(String, Option<String>)>,
    /// Values for the properties of an instance.
    pub values: Map<String, Value>,
}

impl Words {
    pub fn is_empty(&self) -> bool {
        self.props.is_empty()
            && self.bindings.is_empty()
            && self.modes.is_empty()
            && self.values.is_empty()
    }

    /// The ones of `later` win.
    pub fn add(&mut self, later: Self) {
        self.props.extend(later.props);
        self.bindings.extend(later.bindings);
        self.modes.extend(later.modes);
        self.values.extend(later.values);
    }

    /// Only instances have properties with names that the design has chosen.
    pub fn check_no_values(&self) -> Read<()> {
        match self.values.keys().next() {
            Some(name) => Err(format!("unknown prop {}", read::start(name)).into()),
            None => Ok(()),
        }
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.props.get(name).and_then(Value::as_f64)
    }
}

/// The styles of a script, such as `.label`.
pub(super) type Styles = BTreeMap<String, Words>;

/// The names that a script has given with `@name`.
#[derive(Debug, Clone, Default)]
pub(super) struct Keys {
    pub ids: BTreeMap<String, String>,
    /// For copies: the old and the new ID of all layers in it.
    pub copies: BTreeMap<String, BTreeMap<String, String>>,
}

impl Keys {
    /// `12`, `p1`, `@card`, or `@copy/12` for the copy of layer 12.
    pub fn id(&self, word: &str) -> Read<String> {
        let word = plain(word);
        if let Some(name) = word.strip_prefix('@') {
            let found = match name.split_once('/') {
                Some((copy, old)) => {
                    let copy = self.copies.get(copy);
                    copy.and_then(|ids| ids.get(old.trim_start_matches('@')))
                }
                None => self.ids.get(name),
            };
            let found = found.cloned();
            return found
                .ok_or_else(|| format!("{} is not defined above", read::start(&word)).into());
        }
        let number = word.strip_prefix(['p', 'v', 's']).unwrap_or(&word);
        let is_path = word.contains('/');
        let mut parts = if is_path { &word } else { number }.split('/');
        let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        match parts.all(is_number) {
            true => Ok(word),
            false => Err(format!("\"{}\" is no ID", read::start(&word)).into()),
        }
    }

    /// `12,@card,20-25`
    pub fn ids(&self, word: &str) -> Read<Vec<String>> {
        let mut all = vec![];
        for part in word.split(',').filter(|part| !part.is_empty()) {
            let range = part.split_once('-').and_then(|(first, last)| {
                let [first, last] = [first, last].map(|end| end.parse::<u64>().ok());
                Some(first?..=last?)
            });
            match range {
                Some(range) if range.clone().nth(1000).is_none() => {
                    all.extend(range.map(|id| id.to_string()));
                }
                Some(_) => return Err("more than 1000 layers in one line".into()),
                None => all.push(self.id(part)?),
            }
        }
        match all.is_empty() {
            true => Err("an ID is missing".into()),
            false => Ok(all),
        }
    }
}

/// `$name` in a script, and the way back.
pub(super) fn find_variable(document: &Document, name: &str) -> Read<String> {
    let name = plain(name);
    let all = document.collections().iter();
    let all = all.flat_map(|collection| &collection.variables);
    let named: Vec<_> = all
        .clone()
        .filter(|variable| variable.name == name)
        .collect();
    if let [variable] = named[..] {
        return Ok(ids::variable(variable.id));
    }
    let by_id = ids::read_variable(&name).filter(|id| document.variable(*id).is_some());
    if let Some(id) = by_id {
        return Ok(ids::variable(id));
    }
    let name = read::start(&name);
    if !named.is_empty() {
        let ids: Vec<_> = named
            .iter()
            .map(|variable| format!("${}", ids::variable(variable.id)))
            .collect();
        let ids = ids.join(" ");
        return Err(format!("several variables have the name ${name}. Use one of {ids}").into());
    }
    let known: Vec<_> = all
        .take(20)
        .map(|variable| format!("${}", variable.name))
        .collect();
    let known = match known.is_empty() {
        true => "none".to_owned(),
        false => known.join(" "),
    };
    Err(format!("there is no variable ${name}. Known: {known}").into())
}

/// Everything that the words of a line can refer to.
#[derive(Clone, Copy)]
pub(super) struct Context<'a> {
    pub document: &'a Document,
    pub keys: &'a Keys,
    pub styles: &'a Styles,
}

impl Context<'_> {
    pub fn read(&self, words: &[String]) -> Read<Words> {
        let mut all = Words::default();
        for word in words {
            self.word(word, &mut all)?;
        }
        Ok(all)
    }

    pub fn color(&self, word: &str) -> Read<String> {
        let word = plain(word);
        match word.strip_prefix('$') {
            Some(name) => find_variable(self.document, name),
            None => Ok(full_color(&word)),
        }
    }

    /// A color, or `linear(180,#FFF@0,#000@1)`.
    fn fill(&self, word: &str) -> Read<Value> {
        let Some((kind, inside)) = gradient(word) else {
            return self.color(word).map(Value::from);
        };
        let mut parts: Vec<_> = split(inside, ',').into_iter().map(str::trim).collect();
        let mut fill = json!({ "gradient": kind });
        if let Some(angle) = parts.first().and_then(|part| number(part)) {
            fill["angle"] = angle;
            parts.remove(0);
        }
        let last = parts.len().saturating_sub(1).max(1);
        let mut stops = vec![];
        for (index, part) in parts.into_iter().enumerate() {
            let (color, at) = match part.rsplit_once('@') {
                Some((color, at)) => {
                    let wrong = || format!("{part}: the place after @ is a number from 0 to 1");
                    (color, number(at).ok_or_else(wrong)?)
                }
                None => (part, json!(index as f64 / last as f64)),
            };
            stops.push(json!({ "at": at, "color": self.color(color)? }));
        }
        fill["stops"] = stops.into();
        Ok(fill)
    }

    fn word(&self, word: &str, all: &mut Words) -> Read<()> {
        // What `look` adds for people, such as the size of a text.
        if word.starts_with('(') && word.ends_with(')') {
            return Ok(());
        }
        let mut set = |name: &str, value: Value| -> Read<()> {
            check(name, &value).map_err(|error| Fault::from(format!("{word}: {error}")))?;
            all.props.insert(name.to_owned(), value);
            Ok(())
        };
        if let Some(name) = word.strip_prefix('.')
            && name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        {
            let style = self.styles.get(name);
            let style = style.ok_or_else(|| format!("there is no style {word}"))?;
            all.add(style.clone());
            return Ok(());
        }
        let is_variable = ids::read_variable(word).is_some();
        if word == "none" || word.starts_with(['#', '$']) || is_variable || gradient(word).is_some()
        {
            return set("fill", self.fill(word)?);
        }
        if let Some(size) = number(word).filter(|_| !word.starts_with('-')) {
            return set("font_size", size);
        }
        if let Some((size, weight)) = word.split_once('/')
            && let (Some(size), Some(weight)) = (number(size), number(weight))
        {
            set("font_size", size)?;
            return set("font_weight", weight);
        }
        if let Some(spacing) = word.strip_suffix('%').and_then(number) {
            return set("letter_spacing", spacing);
        }
        if let Some((width, height)) = word.split_once('x')
            && let (Some(width), Some(height)) = (number(width), number(height))
        {
            set("width", width)?;
            return set("height", height);
        }
        if let Some(numbers) = numbers(word).filter(|all| all.len() > 1) {
            if numbers.len() > 4 {
                return Err(format!("{word}: use x,y or x,y,width,height").into());
            }
            for (name, number) in ["x", "y", "width", "height"].into_iter().zip(numbers) {
                set(name, number)?;
            }
            return Ok(());
        }
        let parts = split(word, '=');
        let (name, value) = match parts.len() {
            1 => (word, None),
            _ => (parts[0], Some(&word[parts[0].len() + 1..])),
        };
        if name.is_empty() {
            return Err(cannot_read(word));
        }
        self.named(word, name, value, all)
    }

    /// `name=value`, or only `name` for something that is true.
    fn named(&self, word: &str, name: &str, value: Option<&str>, all: &mut Words) -> Read<()> {
        let is_quoted = has_quotes(name);
        let name = if is_quoted {
            unescaped(&plain(name))
        } else {
            long_name(name).to_owned()
        };
        let name = name.as_str();
        let can_follow = variables::can_follow(name);
        if is_quoted || !is_known(name) && !can_follow && !EFFECTS.contains(&name) && name != "mode"
        {
            let value = value.ok_or_else(|| cannot_read(word))?;
            let value = match value {
                "true" => true.into(),
                "false" => false.into(),
                value => self.value_text(value)?.into(),
            };
            all.values.insert(name.to_owned(), value);
            return Ok(());
        }
        if name == "mode" {
            let parts = split(value.unwrap_or_default(), ':');
            let [collection, mode] = parts[..] else {
                return Err(format!("{word}: use mode=COLLECTION:MODE").into());
            };
            let mode = (mode != "none").then(|| unescaped(&plain(mode)));
            all.modes.push((unescaped(&plain(collection)), mode));
            return Ok(());
        }
        if EFFECTS.contains(&name) || name == "effects" {
            let value = value.ok_or_else(|| cannot_read(word))?;
            return self.effects(word, name, value, all);
        }
        match value {
            Some(value) if can_follow && value.starts_with('$') => {
                let variable = find_variable(self.document, &value[1..])?;
                all.bindings.insert(name.to_owned(), Some(variable));
                return Ok(());
            }
            Some("none") if can_follow => {
                all.bindings.insert(name.to_owned(), None);
                return Ok(());
            }
            Some(value) if value.starts_with('$') && !matches!(name, "fill" | "stroke") => {
                return Err(format!("{name} cannot follow a variable").into());
            }
            _ if !is_known(name) => {
                return Err(format!("{name} only takes a $variable, or none").into());
            }
            _ => {}
        }
        let new = match (name, value) {
            (_, None) => vec![(name.to_owned(), true.into())],
            ("stroke", Some(value)) => self.stroke(value)?,
            ("width" | "height", Some(mode @ ("fill" | "hug" | "fixed"))) => {
                vec![(format!("{name}_mode"), mode.into())]
            }
            (_, Some(value)) => vec![(name.to_owned(), self.value(name, value)?)],
        };
        for (name, value) in new {
            check(&name, &value).map_err(|error| Fault::from(format!("{word}: {error}")))?;
            all.props.insert(name, value);
        }
        Ok(())
    }

    /// A component property can name a new component.
    fn value_text(&self, value: &str) -> Read<String> {
        match is_key(value) {
            true => self.keys.id(value),
            false => Ok(unescaped(&plain(value))),
        }
    }

    fn value(&self, name: &str, value: &str) -> Read<Value> {
        Ok(match (name, value) {
            ("fill", _) => self.fill(value)?,
            ("text_style", "none") => value.into(),
            ("text_style", _) => self.text_style(value)?.into(),
            ("text" | "name" | "font", _) => unescaped(&plain(value)).into(),
            (_, "true") => true.into(),
            (_, "false") => false.into(),
            ("stroke_dashes" | "cell", "none") => json!([]),
            ("padding", _) => match numbers(value).as_deref() {
                Some([all]) => json!([all, all, all, all]),
                Some([y, x]) => json!([y, x, y, x]),
                Some(all) => all.into(),
                None => value.into(),
            },
            ("columns" | "rows", _) if number(value).is_none() => list(value),
            ("stroke_dashes" | "cell", _) => list(value),
            _ if value.contains(',') && !has_quotes(value) => list(value),
            _ => number(value).unwrap_or_else(|| plain(value).into()),
        })
    }

    /// `#hex,width,position`, or `#hex,top,right,bottom,left`.
    fn stroke(&self, value: &str) -> Read<Vec<(String, Value)>> {
        let parts = split(value, ',');
        let mut all = vec![("stroke".to_owned(), self.color(parts[0])?.into())];
        let width = |value: Value| ("stroke_width".to_owned(), value);
        let one = |part: &str| number(part).unwrap_or_else(|| part.into());
        match &parts[1..] {
            [] => {}
            [one_width] => all.push(width(one(one_width))),
            [one_width, position] => {
                all.push(width(one(one_width)));
                all.push(("stroke_position".to_owned(), (*position).into()));
            }
            [_, _, _, _] => all.push(width(parts[1..].iter().map(|part| one(part)).collect())),
            _ => {
                let text = "use stroke=#hex,width,inside|center|outside or stroke=#hex,t,r,b,l";
                return Err(text.into());
            }
        }
        Ok(all)
    }

    fn effects(&self, word: &str, name: &str, value: &str, all: &mut Words) -> Read<()> {
        let list = all.props.entry("effects").or_insert_with(|| json!([]));
        let Some(list) = list.as_array_mut() else {
            return Ok(());
        };
        if value == "none" {
            list.clear();
            return Ok(());
        }
        for part in split(value, ';') {
            let new = match name {
                "blur" | "backdrop_blur" => {
                    let kind = if name == "blur" {
                        "layer_blur"
                    } else {
                        "background_blur"
                    };
                    let blur = number(part);
                    blur.map(|blur| json!({ "kind": kind, "blur": blur }))
                }
                _ => {
                    let mut parts = split(part, ',');
                    let color = parts.pop().unwrap_or_default();
                    let numbers = numbers(&parts.join(","));
                    match numbers.as_deref() {
                        Some([x, y, rest @ ..]) if rest.len() <= 2 => {
                            let kind = if name == "shadow" {
                                "drop_shadow"
                            } else {
                                "inner_shadow"
                            };
                            let or_zero = |at: usize| rest.get(at).cloned().unwrap_or(json!(0));
                            Some(json!({
                                "kind": kind, "x": x, "y": y, "blur": or_zero(0),
                                "spread": or_zero(1), "color": self.color(color)?,
                            }))
                        }
                        _ => None,
                    }
                }
            };
            let wrong = || {
                format!("{word}: use shadow=x,y,blur,spread,#hex or blur=8, or none to remove all")
            };
            list.push(new.ok_or_else(wrong)?);
        }
        let value = Value::Array(std::mem::take(list));
        check("effects", &value).map_err(|error| Fault::from(format!("{word}: {error}")))?;
        all.props.insert("effects".to_owned(), value);
        Ok(())
    }

    /// Styles can be named like variables. Their IDs always work.
    pub fn text_style(&self, word: &str) -> Read<String> {
        if is_key(word) || ids::read_style(word).is_some() {
            return self.keys.id(word);
        }
        let name = plain(word);
        let mut styles = self.document.styles().iter();
        let found = styles.find(|style| {
            style.name == name && style.value.kind() == draftnook_doc::StyleKind::Text
        });
        let found = found.map(|style| ids::style(style.id));
        found.ok_or_else(|| format!("there is no text style {}", read::start(word)).into())
    }
}

const EFFECTS: [&str; 4] = ["shadow", "inner_shadow", "blur", "backdrop_blur"];

fn cannot_read(word: &str) -> Fault {
    let word = read::start(word);
    format!("cannot read \"{word}\". Props are key=value; text goes after \" : \"").into()
}

/// What agents write in a hurry.
fn long_name(name: &str) -> &str {
    match name {
        "w" => "width",
        "h" => "height",
        "size" => "font_size",
        "weight" => "font_weight",
        "pad" => "padding",
        "r" => "radius",
        "align" => "text_align",
        "bg" | "color" => "fill",
        "tabular" => "tabular_numbers",
        "case" => "text_case",
        name => name,
    }
}

/// Whether `named` gives this name a meaning of its own.
pub(super) fn is_taken(name: &str) -> bool {
    let long = long_name(name);
    is_known(long) || variables::can_follow(long) || EFFECTS.contains(&long) || long == "mode"
}

/// Asks `Props` itself, so that both always know the same names. Every field can be missing.
fn is_known(name: &str) -> bool {
    check(name, &Value::Null).is_ok()
}

fn check(name: &str, value: &Value) -> Result<(), String> {
    let one = Map::from_iter([(name.to_owned(), value.clone())]);
    let read = serde_json::from_value::<Props>(one.into());
    read.map(drop).map_err(|error| error.to_string())
}

/// `#F00` means `#FF0000`.
fn full_color(word: &str) -> String {
    match word.strip_prefix('#') {
        Some(digits) if matches!(digits.chars().count(), 3 | 4) => {
            let double = digits.chars().flat_map(|digit| [digit, digit]);
            format!("#{}", double.collect::<String>())
        }
        _ => word.to_owned(),
    }
}

/// The kind of a gradient, and what is in its brackets.
fn gradient(word: &str) -> Option<(&str, &str)> {
    let (kind, rest) = word.split_once('(')?;
    let is_kind = matches!(kind, "linear" | "radial" | "angular" | "diamond");
    rest.strip_suffix(')')
        .filter(|_| is_kind)
        .map(|inside| (kind, inside))
}

/// Whole numbers stay whole, because some properties only take these.
pub(super) fn number(word: &str) -> Option<Value> {
    let digits = word.strip_prefix('-').unwrap_or(word);
    let is_number = digits.ends_with(|c: char| c.is_ascii_digit())
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if !is_number {
        return None;
    }
    if let Ok(whole) = word.parse::<i64>() {
        return Some(whole.into());
    }
    let number = word.parse().ok().and_then(Number::from_f64);
    number.map(Value::Number)
}

pub(super) fn numbers(text: &str) -> Option<Vec<Value>> {
    text.split(',').map(number).collect()
}

fn list(text: &str) -> Value {
    let one = |part: &str| number(part).unwrap_or_else(|| part.into());
    text.split(',').map(one).collect()
}
