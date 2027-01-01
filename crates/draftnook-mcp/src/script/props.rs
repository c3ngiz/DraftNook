//! The words of a line as properties: `0,0,360,200 #FFF radius=12` is the place, the size, the
//! fill and the radius of a layer.

use std::collections::BTreeMap;

use draftnook_doc::{Document, Node, NodeId};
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
    /// The new effects of each kind. The other kinds stay as they are.
    pub effects: Vec<(&'static str, Vec<Value>)>,
    /// Whether everything inside goes to the middle.
    pub is_centered: bool,
}

impl Words {
    pub fn is_empty(&self) -> bool {
        self.props.is_empty()
            && self.bindings.is_empty()
            && self.modes.is_empty()
            && self.values.is_empty()
            && self.effects.is_empty()
            && !self.is_centered
    }

    /// The ones of `later` win.
    pub fn add(&mut self, later: Self) {
        self.props.extend(later.props);
        self.bindings.extend(later.bindings);
        self.modes.extend(later.modes);
        self.values.extend(later.values);
        for (kind, effects) in later.effects {
            self.set_effects(kind, effects);
        }
        self.is_centered |= later.is_centered;
    }

    /// Only instances have properties with names that the design has chosen.
    pub fn check_no_values(&self) -> Read<()> {
        match self.values.keys().next() {
            Some(name) => Err(unknown(name).into()),
            None => Ok(()),
        }
    }

    /// The same, but the others still count.
    pub fn drop_values(&mut self) -> Vec<String> {
        let values = std::mem::take(&mut self.values);
        values.keys().map(|name| unknown(name)).collect()
    }

    /// Without a layout around the layer, `w=fill` is the width of the frame around it, with the
    /// same distance at both sides. `room` is the size of that frame. If it has none, there is
    /// nothing to fill, and a text would become 0 wide. `place` is where the layer is now.
    pub fn fill_frame(&mut self, room: [Option<f64>; 2], place: [f64; 2]) -> Vec<String> {
        let mut faults = vec![];
        let sides = [("width", "x"), ("height", "y")];
        for (((side, at), room), place) in sides.into_iter().zip(room).zip(place) {
            let mode = format!("{side}_mode");
            if self.props.get(&mode) != Some(&"fill".into()) {
                continue;
            }
            self.props.remove(&mode);
            let Some(room) = room else {
                let short = &side[..1];
                faults.push(format!("{short}=fill: the frame around it has no layout"));
                continue;
            };
            let place = self.number(at).unwrap_or(place);
            let both = room - 2.0 * place;
            let size = if both > 0.0 { both } else { room - place };
            if size > 0.0 {
                self.props.insert(side.to_owned(), size.into());
            }
        }
        faults
    }

    /// Whether the layer arranges what is inside.
    pub fn has_layout(&self) -> bool {
        let layout = self.props.get("layout");
        layout.is_some_and(|layout| layout != "none")
    }

    fn set_effects(&mut self, kind: &'static str, effects: Vec<Value>) {
        match self.effects.iter_mut().find(|(other, _)| *other == kind) {
            Some((_, old)) => *old = effects,
            None => self.effects.push((kind, effects)),
        }
    }

    /// Finishes what depends on the layer. `effects` are those that it has, `is_frame` whether it
    /// can hold a layout, and `has_layout` whether it already arranges what is inside.
    pub fn complete(&mut self, is_text: bool, is_frame: bool, has_layout: bool, effects: &[Value]) {
        if !self.effects.is_empty() {
            let is_new = |kind: &Value| self.effects.iter().any(|(other, _)| kind == other);
            let kept = effects.iter().filter(|effect| !is_new(&effect["kind"]));
            let new = self.effects.iter().flat_map(|(_, effects)| effects);
            let all: Value = kept.chain(new).cloned().collect();
            self.props.insert("effects".to_owned(), all);
            self.effects.clear();
        }
        if is_text {
            // A text has no layout, so this can only mean its lines.
            let align = self.props.remove("align_x");
            let align = align.or_else(|| self.is_centered.then(|| "center".into()));
            let align = match align.as_ref().and_then(Value::as_str) {
                Some("start") => Some("left".into()),
                Some("end") => Some("right".into()),
                _ => align,
            };
            if let Some(align) = align {
                self.props.entry("text_align").or_insert(align);
            }
        } else if self.is_centered {
            for side in ["align_x", "align_y"] {
                self.props.entry(side).or_insert("center".into());
            }
            if !has_layout {
                self.props.entry("layout").or_insert("column".into());
            }
        } else if is_frame && !has_layout && !self.props.contains_key("layout") {
            const LAYOUT_PROPS: [&str; 10] = [
                "padding",
                "padding_top",
                "padding_right",
                "padding_bottom",
                "padding_left",
                "gap",
                "spread",
                "align_x",
                "align_y",
                "wrap",
            ];
            let uses_layout = LAYOUT_PROPS
                .iter()
                .any(|name| self.props.contains_key(*name) || self.bindings.contains_key(*name));
            if uses_layout {
                self.props.insert("layout".to_owned(), "row".into());
            }
        }
        self.is_centered = false;
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.props.get(name).and_then(Value::as_f64)
    }
}

fn unknown(name: &str) -> String {
    format!("unknown prop {}", read::start(name))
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
    /// `12`, `p1`, `@card`, `'Stop 1'` for the only layer with this text or name, `130/117` for
    /// layer 117 in the instance 130, or `@copy/12` for the copy of layer 12.
    pub fn id(&self, word: &str) -> Read<String> {
        if has_quotes(word) {
            return self.named_layer(&unescaped(&plain(word)));
        }
        // `card` for `@card`. An ID never looks like this.
        if let Some(id) = self.keys.ids.get(word)
            && word.starts_with(char::is_alphabetic)
            && !super::commands::is_page(word)
        {
            return Ok(id.clone());
        }
        if let Some(name) = word.strip_prefix('@') {
            if let Some((copy, old)) = name.split_once('/')
                && let Some(whole) = self.keys.ids.get(copy)
            {
                let ids = self.keys.copies.get(copy);
                let id = ids.and_then(|ids| ids.get(old.trim_start_matches('@')).cloned());
                let id = id.or_else(|| self.part(whole, old));
                let id = id.or_else(|| self.inside(whole, &unescaped(&plain(old))));
                return id.ok_or_else(|| format!("{old} is not in the copy @{copy}").into());
            }
            if let Some(id) = self.keys.ids.get(name) {
                return Ok(id.clone());
            }
            // From an earlier script. Most agents name a layer after its `@name`.
            let clean = |text: &str| {
                let letters = text.chars().filter(|c| c.is_alphanumeric());
                letters.collect::<String>().to_lowercase()
            };
            // `@12` for layer 12.
            if name.bytes().all(|b| b.is_ascii_digit()) {
                return self.id(name);
            }
            let named = self.layers(|node| clean(&node.name) == clean(name));
            return match &named[..] {
                [id] => Ok(id.clone()),
                _ => {
                    let name = read::start(word);
                    Err(format!("{name} is not defined above; use the ID").into())
                }
            };
        }
        if let Some((instance, path)) = word.split_once('/')
            && let Some(id) = self.part(instance, path)
        {
            return Ok(id);
        }
        let number = word.strip_prefix(['p', 'v', 's']).unwrap_or(word);
        let is_path = word.contains('/');
        let mut parts = if is_path { word } else { number }.split('/');
        let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if parts.all(is_number) {
            let page = ids::read_page(&format!("p{word}"));
            let is_layer = |id| self.document.node(id).is_some();
            let is_gone = !ids::read_layer(word).is_some_and(is_layer);
            // `p` is easy to forget.
            return Ok(
                match page.filter(|page| is_gone && self.document.page(*page).is_some()) {
                    Some(page) => ids::page(page),
                    None => word.to_owned(),
                },
            );
        }
        // The names of pages are short, and there are few of them.
        match self.named_page(word) {
            Some(page) => Ok(page),
            None => Err(format!("\"{}\" is no ID", read::start(word)).into()),
        }
    }

    fn named_page(&self, name: &str) -> Option<String> {
        let mut all = self.document.pages().iter();
        let page = all.find(|page| page.name == name)?;
        Some(ids::page(page.id))
    }

    /// The only layer in this one that has this text or name, also in an instance.
    fn inside(&self, whole: &str, name: &str) -> Option<String> {
        let whole = ids::read_layer(whole)?;
        let all = self.document.with_descendants(whole).into_iter();
        let mut found = all.filter(|id| {
            let node = self.document.node(*id).filter(|_| *id != whole);
            node.is_some_and(|node| is_called(node, name))
        });
        let first = found.next()?;
        found.next().is_none().then(|| ids::layer(first))
    }

    /// `12,@card,20-25` or `'Stop 1'..'Stop 3'`, which are neighbours.
    pub fn ids(&self, word: &str) -> Read<Vec<String>> {
        let mut all = vec![];
        for part in split(word, ',').into_iter().filter(|part| !part.is_empty()) {
            if let Some((first, last)) = ends(part) {
                all.extend(self.between(&self.id(first)?, &self.id(last)?)?);
                continue;
            }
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

    /// Those that are not only shown by an instance.
    fn layers(&self, is_wanted: impl Fn(&Node) -> bool) -> Vec<String> {
        let document = self.document;
        let pages = document.pages().iter();
        let all = pages.flat_map(|page| document.with_all_descendants(&page.children));
        let own = all.filter(|id| !document.is_inside_instance(*id));
        let wanted = own.filter(|id| document.node(*id).is_some_and(&is_wanted));
        wanted.map(ids::layer).collect()
    }

    /// To look at. A button often has the same name as its text, and then it shows both.
    pub fn shown(&self, word: &str) -> Read<String> {
        if has_quotes(word) {
            let found = self.called(&unescaped(&plain(word)));
            let is_inside = |id: &String| {
                let id = ids::read_layer(id);
                let around = id
                    .into_iter()
                    .flat_map(|id| self.document.with_parents(id).skip(1));
                around.map(ids::layer).any(|id| found.contains(&id))
            };
            let mut outer = found.iter().filter(|id| !is_inside(id));
            if let (Some(id), None) = (outer.next(), outer.next()) {
                return Ok(id.clone());
            }
        }
        self.id(word)
    }

    fn called(&self, name: &str) -> Vec<String> {
        self.layers(|node| is_called(node, name))
    }

    fn named_layer(&self, name: &str) -> Read<String> {
        let found = self.called(name);
        let name = read::start(name);
        match &found[..] {
            [id] => Ok(id.clone()),
            [] => match self.named_page(&name) {
                Some(page) => Ok(page),
                None => Err(format!("There is no layer or text \"{name}\"").into()),
            },
            ids => {
                let first: Vec<_> = ids.iter().take(12).cloned().collect();
                let count = ids.len();
                Err(format!("{count} layers are called \"{name}\": {}", first.join(" ")).into())
            }
        }
    }

    /// All layers from one to another in the same parent.
    fn between(&self, first: &str, last: &str) -> Read<Vec<String>> {
        let wrong = || Fault::from(format!("{last} does not come after {first} in one frame"));
        let [first, last] = [first, last].map(ids::read_layer);
        let first = first.ok_or_else(wrong)?;
        let parent = self.document.node(first).ok_or_else(wrong)?.parent;
        let all = self.document.children(parent).unwrap_or_default();
        let place = |id: NodeId| all.iter().position(|other| *other == id);
        let (start, end) = (place(first), last.and_then(place));
        let (Some(start), Some(end)) = (start, end) else {
            return Err(wrong());
        };
        let between = all.get(start..=end).ok_or_else(wrong)?;
        Ok(between.iter().map(|id| ids::layer(*id)).collect())
    }

    /// The layer that an instance shows for one of its component.
    fn part(&self, instance: &str, path: &str) -> Option<String> {
        let instance = ids::read_layer(instance)?;
        let path: Option<Vec<_>> = path.split('/').map(ids::read_layer).collect();
        let path = path?;
        let mut all = self.document.with_descendants(instance).into_iter();
        let part = all.find(|id| {
            let origin = self.document.origin(*id);
            origin.is_some_and(|origin| origin.path == path)
        });
        part.map(ids::layer)
    }

    /// The first mistake stops this.
    pub fn read(&self, words: &[String]) -> Read<Words> {
        let (all, faults) = self.read_some(words);
        match faults.into_iter().next() {
            Some(fault) => Err(fault.into()),
            None => Ok(all),
        }
    }

    /// Everything that can be read, and what is wrong with the rest.
    pub fn read_some(&self, words: &[String]) -> (Words, Vec<String>) {
        let mut all = Words::default();
        let mut faults = vec![];
        for word in joined(words) {
            if let Err(fault) = self.word(&word, &mut all) {
                faults.push(fault.text);
            }
        }
        (all, faults)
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
        if let Some(side) = parts.first().and_then(|part| part.strip_prefix("to ")) {
            fill["angle"] = match side {
                "top" => json!(0),
                "right" => json!(90),
                "left" => json!(270),
                _ => json!(180),
            };
            parts.remove(0);
        }
        let last = parts.len().saturating_sub(1).max(1);
        let mut stops = vec![];
        for (index, part) in parts.into_iter().enumerate() {
            // CSS writes `#FFF 50%`.
            let percent = part.split_once(' ').and_then(|(color, at)| {
                let at = number(at.trim().strip_suffix('%')?)?.as_f64()?;
                Some(format!("{color}@{}", at / 100.0))
            });
            let part = percent.as_deref().unwrap_or(part);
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
        if is_remark(word) {
            return Ok(());
        }
        let has_place = all.props.contains_key("x") && !all.props.contains_key("width");
        let mut set = |name: &str, value: Value| -> Read<()> {
            check(name, &value).map_err(|error| Fault::from(format!("{word}: {error}")))?;
            all.props.insert(name.to_owned(), value);
            Ok(())
        };
        // The script has chosen these names, so they come first.
        if let Some(style) = self.styles.get(word).filter(|_| !is_known(word)) {
            all.add(style.clone());
            return Ok(());
        }
        match word {
            "row" | "column" | "grid" => return set("layout", word.into()),
            "col" => return set("layout", "column".into()),
            // The only font that is always there.
            "Inter" => return set("font", word.into()),
            "center" => {
                all.is_centered = true;
                return Ok(());
            }
            "bold" => return set("font_weight", 700.into()),
            "space-between" | "space_between" => return set("spread", true.into()),
            "white" | "black" | "transparent" => return set("fill", self.fill(word)?),
            _ => {}
        }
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
            let name = if is_weight(&size) {
                "font_weight"
            } else {
                "font_size"
            };
            return set(name, size);
        }
        if let Some(weight) = word.strip_prefix('/').and_then(number) {
            return set("font_weight", weight);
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
            // `16,56 328,32` has the size in its second pair.
            let is_size = numbers.len() == 2 && has_place;
            let names = &["x", "y", "width", "height"][if is_size { 2 } else { 0 }..];
            for (name, number) in names.iter().zip(numbers) {
                set(name, number)?;
            }
            return Ok(());
        }
        let parts = split(word, '=');
        let (name, value) = match parts.len() {
            1 => (word, None),
            _ => (parts[0], Some(&word[parts[0].len() + 1..])),
        };
        // `w=fill,52` goes on with the height, as in `x,y,w,h`.
        if matches!(name, "w" | "width")
            && let Some((width, height)) = value.and_then(|value| value.split_once(','))
        {
            self.word(&format!("w={width}"), all)?;
            return self.word(&format!("h={height}"), all);
        }
        if name.is_empty() {
            return Err(cannot_read(word));
        }
        let (name, value) = own_words(name, value);
        self.named(word, &name, value.as_deref(), all)
    }

    /// `name=value`, or only `name` for something that is true.
    fn named(&self, word: &str, name: &str, value: Option<&str>, all: &mut Words) -> Read<()> {
        let is_quoted = has_quotes(name);
        let name = if is_quoted {
            unescaped(&plain(name))
        } else {
            long_name(name)
        };
        let name = name.as_str();
        let can_follow = variables::can_follow(name);
        if is_quoted || !is_known(name) && !can_follow && !is_effect(name) && name != "mode" {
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
            let new = match parts[..] {
                [collection, mode] => {
                    let mode = (mode != "none").then(|| unescaped(&plain(mode)));
                    (unescaped(&plain(collection)), mode)
                }
                _ => self.mode(word, &unescaped(&plain(parts[0])))?,
            };
            all.modes.push(new);
            return Ok(());
        }
        if is_effect(name) || name == "effects" {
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

    /// `mode=Dark` is clear if only one collection has such a mode.
    fn mode(&self, word: &str, mode: &str) -> Read<(String, Option<String>)> {
        let all = self.document.collections().iter();
        let mut all = all.filter(|all| all.modes.iter().any(|other| other.name == mode));
        match (all.next(), all.next()) {
            (Some(collection), None) => Ok((collection.name.clone(), Some(mode.to_owned()))),
            _ => Err(format!("{word}: use mode=COLLECTION:MODE").into()),
        }
    }

    /// A component property can name a new component.
    fn value_text(&self, value: &str) -> Read<String> {
        match is_key(value) {
            true => self.id(value),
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
        let mut parts = split(value, ',');
        parts.retain(|part| *part != "solid");
        // CSS has the color last.
        if let Some(at) = parts.iter().position(|part| is_color(part)) {
            let color = parts.remove(at);
            parts.insert(0, color);
        }
        if parts.is_empty() {
            return Err("stroke: a color is missing".into());
        }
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
        let kind = EFFECTS.iter().find(|(short, _)| *short == name);
        if value == "none" {
            for (short, kind) in EFFECTS {
                if short == name || name == "effects" {
                    all.set_effects(kind, vec![]);
                }
            }
            return Ok(());
        }
        let wrong = || {
            format!(
                "{word}: use shadow=x,y,blur,spread,#hex, blur=8, mask_fade=x:5%@0,45%@1;y:45%@1,95%@0, or none"
            )
        };
        let (_, kind) = *kind.ok_or_else(wrong)?;
        let mut list = vec![];
        if name == "mask_fade" {
            let mut x = vec![];
            let mut y = vec![];
            for part in split(value, ';') {
                let (axis, stops_text) = part.split_once(':').ok_or_else(wrong)?;
                let target = match axis {
                    "x" => &mut x,
                    "y" => &mut y,
                    _ => return Err(wrong().into()),
                };
                for stop in split(stops_text, ',') {
                    let (pos_text, alpha_text) = stop.split_once('@').ok_or_else(wrong)?;
                    let offset = parse_unit_share(pos_text).ok_or_else(wrong)?;
                    let alpha = parse_unit_share(alpha_text).ok_or_else(wrong)?;
                    target.push(json!({ "offset": offset, "alpha": alpha }));
                }
            }
            if x.is_empty() && y.is_empty() {
                return Err(wrong().into());
            }
            list.push(json!({ "kind": kind, "x": x, "y": y }));
        } else {
            for part in split(value, ';') {
                if name.ends_with("blur") {
                    let blur = number(part).ok_or_else(wrong)?;
                    list.push(json!({ "kind": kind, "blur": blur }));
                    continue;
                }
                let (colors, numbers): (Vec<_>, Vec<_>) = split(part, ',')
                    .into_iter()
                    .partition(|part| is_color(part));
                let numbers: Option<Vec<_>> = numbers.into_iter().map(number).collect();
                let ([color], Some([x, y, rest @ ..])) = (&colors[..], numbers.as_deref()) else {
                    return Err(wrong().into());
                };
                if rest.len() > 2 {
                    return Err(wrong().into());
                }
                let or_zero = |at: usize| rest.get(at).cloned().unwrap_or(json!(0));
                list.push(json!({
                    "kind": kind, "x": x, "y": y, "blur": or_zero(0), "spread": or_zero(1),
                    "color": self.color(color)?,
                }));
            }
        }
        check("effects", &json!(list)).map_err(|error| Fault::from(format!("{word}: {error}")))?;
        all.set_effects(kind, list);
        Ok(())
    }

    /// Styles can be named like variables. Their IDs always work.
    pub fn text_style(&self, word: &str) -> Read<String> {
        if is_key(word) || ids::read_style(word).is_some() {
            return self.id(word);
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

/// The first and the last of `12..15`, or `'Stop 1'..'Stop 3'`.
fn ends(word: &str) -> Option<(&str, &str)> {
    let start = match word.chars().next()? {
        quote @ ('"' | '\'') => word[1..].find(quote)? + 2,
        _ => 0,
    };
    let at = start + word[start..].find("..")?;
    Some((&word[..at], &word[at + 2..]))
}

/// The short names, and those in `Props`.
const EFFECTS: [(&str, &str); 5] = [
    ("shadow", "drop_shadow"),
    ("inner_shadow", "inner_shadow"),
    ("blur", "layer_blur"),
    ("backdrop_blur", "background_blur"),
    ("mask_fade", "mask_fade"),
];

fn parse_unit_share(text: &str) -> Option<f64> {
    let value = if let Some(percent) = text.strip_suffix('%') {
        percent.parse::<f64>().ok()? / 100.0
    } else {
        text.parse::<f64>().ok()?
    };
    (0.0..=1.0).contains(&value).then_some(value)
}

fn is_effect(name: &str) -> bool {
    EFFECTS.iter().any(|(short, _)| *short == name)
}

fn is_color(word: &str) -> bool {
    word.starts_with(['#', '$']) || matches!(word, "white" | "black" | "transparent")
}

/// What `look` adds for people, such as `(71x19)`, `(18 paths)` or `(also ...)`.
fn is_remark(word: &str) -> bool {
    let inside = word
        .strip_prefix('(')
        .and_then(|word| word.strip_suffix(')'));
    inside.is_some_and(|inside| {
        inside.starts_with(|c: char| c.is_ascii_digit())
            || inside.starts_with("also ")
            || inside.starts_with("path ")
    })
}

/// CSS separates the parts of a value with spaces: `box-shadow=0 8px 24px #0002`.
fn joined(words: &[String]) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for word in words {
        let is_part = number(word).is_some() || is_color(word) || word == "solid";
        let last = all.last_mut().filter(|_| is_part);
        let open = last.filter(|last| {
            last.split_once('=').is_some_and(|(name, value)| {
                let name = long_name(name);
                let takes_parts = name == "stroke" || name.ends_with("shadow");
                takes_parts && value != "none" && !split(value, ',').into_iter().any(is_color)
            })
        });
        match open {
            Some(last) => *last += &format!(",{word}"),
            None => all.push(word.clone()),
        }
    }
    all
}

fn is_called(node: &Node, name: &str) -> bool {
    let says = node.kind.texts();
    node.name == name || says.iter().any(|content| content.text == name)
}

/// The words of CSS as those of `Props`.
fn own_words(name: &str, value: Option<&str>) -> (String, Option<String>) {
    let long = long_name(name);
    let own = value.map(|value| match (long.as_str(), value) {
        ("align_x" | "align_y", "middle") | ("text_align", "middle") => "center".to_owned(),
        ("align_x" | "align_y", "left" | "top" | "flex-start") => "start".to_owned(),
        ("align_x" | "align_y", "right" | "bottom" | "flex-end") => "end".to_owned(),
        ("text_align", "justify") => "justified".to_owned(),
        ("text_align", "start") => "left".to_owned(),
        ("text_align", "end") => "right".to_owned(),
        ("layout", "col" | "vertical") => "column".to_owned(),
        ("layout", "horizontal") => "row".to_owned(),
        ("opacity", value) if value.ends_with('%') => {
            let part = number(value.trim_end_matches('%')).and_then(|part| part.as_f64());
            part.map_or_else(|| value.to_owned(), |part| (part / 100.0).to_string())
        }
        // Nothing is more than opaque, so this is a percentage.
        ("opacity", value) => match number(value).and_then(|part| part.as_f64()) {
            Some(part) if part > 1.0 && part <= 100.0 => (part / 100.0).to_string(),
            _ => value.to_owned(),
        },
        (_, value) => value.to_owned(),
    });
    match (long.as_str(), own.as_deref()) {
        ("align_x" | "align_y", Some("between" | "space-between")) => ("spread".to_owned(), None),
        ("position", Some("absolute")) => ("absolute".to_owned(), None),
        _ => (name.to_owned(), own),
    }
}

fn cannot_read(word: &str) -> Fault {
    let word = read::start(word);
    format!("cannot read \"{word}\". Props are key=value; text goes after \" : \"").into()
}

/// What agents write in a hurry, or know from CSS.
fn long_name(name: &str) -> String {
    let own = name.replace('-', "_");
    let long = match own.as_str() {
        "w" => "width",
        "h" => "height",
        "size" => "font_size",
        "lh" | "leading" => "line_height",
        "weight" => "font_weight",
        "font_family" | "family" => "font",
        "pad" => "padding",
        "r" | "border_radius" | "corner_radius" | "rounded" => "radius",
        "align" => "text_align",
        "bg" | "color" | "background" | "background_color" => "fill",
        "border" | "outline" | "border_color" => "stroke",
        "border_width" => "stroke_width",
        "stroke_align" | "border_position" => "stroke_position",
        "stroke_dasharray" | "stroke_dash" | "dashes" | "dash" => "stroke_dashes",
        "box_shadow" | "drop_shadow" => "shadow",
        "background_blur" => "backdrop_blur",
        "direction" | "flex_direction" => "layout",
        "rotate" => "rotation",
        "tabular" => "tabular_numbers",
        "case" | "text_transform" => "text_case",
        "style" | "textstyle" => "text_style",
        own => own,
    };
    match long == own && !is_taken_long(long) {
        // The name of a component property can have a `-`.
        true => name.to_owned(),
        false => long.to_owned(),
    }
}

fn is_taken_long(long: &str) -> bool {
    is_known(long) || variables::can_follow(long) || is_effect(long) || long == "mode"
}

/// Whether `named` gives this name a meaning of its own.
pub(super) fn is_taken(name: &str) -> bool {
    is_taken_long(&long_name(name))
}

/// Asks `Props` itself, so that both always know the same names. Every field can be missing.
fn is_known(name: &str) -> bool {
    check(name, &Value::Null).is_ok()
}

fn check(name: &str, value: &Value) -> Result<(), String> {
    let one = Map::from_iter([(name.to_owned(), value.clone())]);
    let read = serde_json::from_value::<Props>(one.into());
    read.map(drop).map_err(|error| shorter(&error.to_string()))
}

/// `use start|center|end` instead of the words of serde.
pub(super) fn shorter(error: &str) -> String {
    match error.split_once(", expected one of ") {
        Some((start, choices)) if start.starts_with("unknown ") => {
            format!("use {}", choices.replace('`', "").replace(", ", "|"))
        }
        _ => error.to_owned(),
    }
}

/// `#F00` means `#FF0000`.
fn full_color(word: &str) -> String {
    match word {
        "white" => return "#FFFFFF".to_owned(),
        "black" => return "#000000".to_owned(),
        "transparent" => return "none".to_owned(),
        _ => {}
    }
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
    let kind = kind.strip_suffix("-gradient").unwrap_or(kind);
    let is_kind = matches!(kind, "linear" | "radial" | "angular" | "diamond");
    rest.strip_suffix(')')
        .filter(|_| is_kind)
        .map(|inside| (kind, inside))
}

/// `109 700` can only mean bold: hardly any text is that large.
pub(super) fn is_weight(number: &Value) -> bool {
    let number = number.as_u64();
    number.is_some_and(|number| (400..=900).contains(&number) && number % 100 == 0)
}

/// Whole numbers stay whole, because some properties only take these.
pub(super) fn number(whole: &str) -> Option<Value> {
    let word = whole
        .strip_suffix("px")
        .or_else(|| whole.strip_suffix("deg"));
    let word = word.unwrap_or(whole);
    // `+400,0` is how far a copy moves.
    let word = word.strip_prefix('+').unwrap_or(word);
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
