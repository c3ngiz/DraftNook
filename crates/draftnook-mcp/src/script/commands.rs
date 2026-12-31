//! The commands of a script. Each one becomes the same request that an agent could send to one
//! of the single tools, so both always check and do the same.

use std::collections::{BTreeMap, BTreeSet};

use draftnook_doc::NodeId;
use serde_json::{Map, Value, json};

use super::files::{image_parts, image_request, key, svg_parts};
use super::layers::without_keys;
use super::lines::{ranges, text};
use super::look::{self, Look};
use super::parse::{Fault, Line, Read, cut, has_quotes, is_key, plain, split, unescaped, words};
use super::props::{Words, find_variable, number, numbers};
use super::{Script, request};
use crate::commit::layers_text;
use crate::props::Props;
use crate::read::{find, start};
use crate::write::Update;
use crate::{charts, components, ids, imports, pages, prototype, styles, tokens, variables, write};

/// What is left of a line without its command.
struct Rest {
    words: Vec<String>,
    /// What comes after ` : `.
    text: Option<String>,
    /// From `in=` and `index=`.
    parent: Option<String>,
    index: Option<usize>,
}

impl Rest {
    fn first(&mut self, usage: &str) -> Read<String> {
        match self.words.is_empty() {
            true => Err(format!("use: {usage}").into()),
            false => Ok(self.words.remove(0)),
        }
    }

    fn check_empty(&self) -> Read<()> {
        match self.words.first() {
            Some(word) => Err(format!("cannot read \"{}\"", start(word)).into()),
            None => Ok(()),
        }
    }
}

fn is_page(id: &str) -> bool {
    ids::read_page(id).is_some()
}

impl Script<'_, '_> {
    pub fn command(&mut self, line: &Line) -> Read<()> {
        let command = line.first_word();
        let takes_lines = matches!(command, "in" | "variants" | "vars" | "component");
        if let Some(inside) = line.inside.first().filter(|_| !takes_lines) {
            return Err(Fault::from(format!("\"{command}\" takes no indented lines")).at(inside));
        }
        match command {
            "in" => self.create_in(line),
            "replace" => self.replace(line),
            "move" => self.move_layers(line),
            "dup" => self.duplicate(line),
            "delete" => self.delete(line),
            "undo" => self.undo(line),
            "component" => self.make_component(line),
            "prop" => self.make_property(line),
            "variants" => self.make_variants(line),
            "vars" => self.set_variables(line),
            "textstyle" => self.set_text_style(line),
            "rename" => self.rename(line),
            "on" => self.set_interaction(line),
            "flow" => self.set_flow(line),
            "page" => self.page(line),
            "chart" => self.chart(line),
            "svg" => self.svg(line),
            "image" => self.image(line),
            "shot" | "check" | "tree" | "find" => self.look(line),
            // As in the answers of `pages`.
            _ if is_page(command) => {
                let changes = cut(&line.text);
                let changes = self.rest(words(changes.0)?, changes.1)?;
                self.change_page(changes)
            }
            _ => Err(format!("there is no command or kind \"{}\"", start(command)).into()),
        }
    }

    fn rest(&self, words: Vec<String>, text: Option<String>) -> Read<Rest> {
        let mut rest = Rest {
            words: vec![],
            text,
            parent: None,
            index: None,
        };
        for word in words {
            if let Some(parent) = word.strip_prefix("in=") {
                rest.parent = Some(self.state.keys.id(parent)?);
            } else if let Some(index) = word.strip_prefix("index=") {
                let index = index.parse().map_err(|_| format!("{word}: use a number"))?;
                rest.index = Some(index);
            } else {
                rest.words.push(word);
            }
        }
        Ok(rest)
    }

    fn read(&self, line: &Line) -> Read<Rest> {
        let (head, text) = cut(line.rest());
        self.rest(words(head)?, text)
    }

    /// Later lines can use the new ID.
    fn name(&mut self, keys: Vec<String>, id: &str) {
        for key in keys {
            self.state.keys.ids.insert(key, id.to_owned());
        }
    }

    fn create_in(&mut self, line: &Line) -> Read<()> {
        const USAGE: &str = "in ID [index], and the new layers indented below it";
        let mut rest = self.read(line)?;
        let parent = self.state.keys.id(&rest.first(USAGE)?)?;
        let index = match rest.words.pop() {
            Some(index) => {
                let read = index.parse();
                Some(read.map_err(|_| format!("use: {USAGE}"))?)
            }
            None => rest.index,
        };
        rest.check_empty()?;
        if line.inside.is_empty() {
            return Err(format!("use: {USAGE}").into());
        }
        self.create(&line.inside, Some(&parent), index)
    }

    /// Texts, or the properties of layers. First what belongs to nobody else, and then the
    /// layers in instances, because most of them follow their component.
    fn replace(&mut self, line: &Line) -> Read<()> {
        const USAGE: &str = "use: replace OLD => NEW [in=ID]";
        let (rest, scope) = match line.rest().rsplit_once(" in=") {
            Some((rest, id)) if !id.contains(' ') => (rest, Some(self.state.keys.id(id)?)),
            _ => (line.rest(), None),
        };
        let (old, new) = rest.split_once(" => ").ok_or(USAGE)?;
        let look = self.look_of(old)?;
        let mut changed = vec![];
        for in_instances in [false, true] {
            let all = self.replaceable(scope.as_deref(), in_instances)?;
            let ids = match &look {
                Some(look) => self.replace_look(look, new, &all, in_instances)?,
                None => self.replace_text(old, new, &all, in_instances)?,
            };
            changed.extend(ids);
        }
        if changed.is_empty() {
            return Err(match look {
                Some(_) => format!("nothing has {old}").into(),
                None => format!("no text contains \"{}\"", start(old)).into(),
            });
        }
        let count = changed.len();
        self.state.notes.push(match count {
            ..=20 => format!("replaced in {}", ranges(&changed)),
            _ => format!("replaced in {count} layers"),
        });
        Ok(())
    }

    /// `#132E45` and `font_size=14` are properties. Everything else is a text.
    fn look_of(&self, old: &str) -> Read<Option<Look>> {
        if old.contains(' ') || has_quotes(old) {
            return Ok(None);
        }
        let is_color = old.strip_prefix('#').is_some_and(|digits| {
            (3..=8).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_hexdigit())
        });
        let is_variable =
            old.starts_with('$') && find_variable(self.design.editor.document(), &old[1..]).is_ok();
        let is_prop = old
            .split_once('=')
            .is_some_and(|(name, value)| !value.is_empty() && super::props::is_taken(name));
        match is_color || is_variable || is_prop {
            true => Look::read(self.design, &[old.to_owned()]).map(Some),
            false => Ok(None),
        }
    }

    fn replaceable(&self, scope: Option<&str>, in_instances: bool) -> Read<Vec<NodeId>> {
        let document = self.design.editor.document();
        let tops: Vec<_> = match scope {
            Some(id) if is_page(id) => {
                let page = crate::read::find_page(self.design, id)?;
                document.page(page).map(|page| page.children.clone())
            }
            Some(id) => Some(vec![find(self.design, id)?]),
            None => {
                let pages = document.pages().iter();
                Some(
                    pages
                        .flat_map(|page| page.children.iter().copied())
                        .collect(),
                )
            }
        }
        .unwrap_or_default();
        let all = document.with_all_descendants(&tops).into_iter();
        let is_part = |id: NodeId| {
            document
                .origin(id)
                .is_some_and(|origin| origin.instance != id)
        };
        Ok(all.filter(|id| is_part(*id) == in_instances).collect())
    }

    fn replace_look(
        &mut self,
        look: &Look,
        new: &str,
        all: &[NodeId],
        in_instances: bool,
    ) -> Read<Vec<String>> {
        let found = all.iter().filter(|id| look.fits(self.design, **id));
        let found: Vec<_> = found.copied().collect();
        if look.is_color() {
            let color = self.context().color(new)?;
            let updates = found.iter().map(|id| {
                let places = look.places(self.design, *id).into_iter();
                let props = places.map(|place| (place.to_owned(), color.as_str().into()));
                (ids::layer(*id), props.collect())
            });
            return self.update_all(updates.collect(), in_instances);
        }
        let words = self.context().read(&words(new)?)?;
        words.check_no_values()?;
        let all: Vec<_> = found
            .into_iter()
            .map(|id| (ids::layer(id), words.clone()))
            .collect();
        let changed = all.iter().map(|(id, _)| id.clone()).collect();
        if !all.is_empty() {
            self.apply(all)?;
        }
        Ok(changed)
    }

    fn replace_text(
        &mut self,
        old: &str,
        new: &str,
        all: &[NodeId],
        in_instances: bool,
    ) -> Read<Vec<String>> {
        // Without the quotes, unless a text really has them.
        let document = self.design.editor.document();
        let content = |id: &NodeId| {
            let node = document.node(*id)?;
            Props::of(node, true)
                .text
                .map(|text| (ids::layer(*id), text))
        };
        let texts: Vec<_> = all.iter().filter_map(content).collect();
        let is_quoted = has_quotes(old) && has_quotes(new);
        let is_literal = !is_quoted || texts.iter().any(|(_, text)| text.contains(old));
        let clean = |text: &str| match is_literal {
            true => unescaped(text),
            false => unescaped(&plain(text)),
        };
        let (old, new) = (clean(old), clean(new));
        let hits = texts.into_iter().filter(|(_, text)| text.contains(&old));
        let updates = hits.map(|(id, text)| {
            let text = text.replace(&old, &new);
            (id, Map::from_iter([("text".to_owned(), text.into())]))
        });
        self.update_all(updates.collect(), in_instances)
    }

    /// An instance does not let everything be changed. Then its component decides, and the
    /// others still change.
    fn update_all(
        &mut self,
        updates: Vec<(String, Map<String, Value>)>,
        skips_failed: bool,
    ) -> Read<Vec<String>> {
        let mut changed: Vec<_> = updates.iter().map(|(id, _)| id.clone()).collect();
        let updates = updates.into_iter();
        let updates = updates.map(|(id, props)| request(json!({ "id": id, "props": props })));
        let updates = updates.collect::<Result<Vec<Update>, _>>()?;
        if updates.is_empty() {
            return Ok(changed);
        }
        match write::update(self.design, &updates, skips_failed, true) {
            Ok(answer) => {
                let failed = answer["failed"].as_array().into_iter().flatten();
                let failed: Vec<_> = failed.map(|failed| text(failed, "id")).collect();
                changed.retain(|id| !failed.contains(&id.as_str()));
            }
            Err(_) if skips_failed => changed.clear(),
            Err(error) => return Err(error.into()),
        }
        self.state.touched.extend(changed.iter().cloned());
        Ok(changed)
    }

    fn move_layers(&mut self, line: &Line) -> Read<()> {
        const USAGE: &str = "move ID,ID PARENT [index]";
        let mut rest = self.read(line)?;
        let layers = self.state.keys.ids(&rest.first(USAGE)?)?;
        let parent = match rest.parent.take() {
            Some(parent) => parent,
            None => self.state.keys.id(&rest.first(USAGE)?)?,
        };
        let index = match rest.words.pop() {
            Some(index) => Some(index.parse().map_err(|_| format!("use: {USAGE}"))?),
            None => rest.index,
        };
        rest.check_empty()?;
        write::move_layers(self.design, &layers, &parent, index)?;
        self.state.touched.extend(layers);
        Ok(())
    }

    fn duplicate(&mut self, line: &Line) -> Read<()> {
        let (head, text_after) = cut(line.rest());
        let mut all = words(head)?;
        if all.is_empty() {
            return Err("use: dup ID x,y [in=ID] props [: name]".into());
        }
        // The first word is what gets copied, and can be a key itself.
        let source = all.remove(0);
        let (all, keys) = without_keys(all);
        let mut rest = self.rest(all, text_after)?;
        let sources = self.state.keys.ids(&source)?;
        let offset = rest.words.first().and_then(|word| numbers(word));
        let offset = match offset.as_deref() {
            Some([x, y]) => {
                rest.words.remove(0);
                [x.clone(), y.clone()]
            }
            _ => [json!(0), json!(0)],
        };
        let mut new = json!({ "ids": sources, "parent": rest.parent });
        // A page has no place, and refuses one.
        if !sources.iter().all(|id| is_page(id)) {
            (new["x"], new["y"]) = offset.into();
        }
        let copies = write::duplicate(self.design, &request(new)?, false)?;
        let copies = copies.as_array().map_or(&[][..], |all| all);
        let mut first = None;
        let mut map = BTreeMap::new();
        let mut new = vec![];
        for copy in copies {
            let (from, id) = (text(copy, "from"), text(copy, "id"));
            first.get_or_insert(id);
            let inside = copy["inside"].as_object().into_iter().flatten();
            let inside = inside.map(|(from, id)| (from.as_str(), id.as_str().unwrap_or_default()));
            let pairs: Vec<_> = [(from, id)].into_iter().chain(inside).collect();
            self.state.notes.push(describe_copy(&pairs));
            map.extend(
                pairs
                    .iter()
                    .map(|(from, id)| ((*from).to_owned(), (*id).to_owned())),
            );
            new.push(id.to_owned());
        }
        for key in &keys {
            self.state.keys.copies.insert(key.clone(), map.clone());
        }
        self.name(keys, first.unwrap_or_default());
        if new.iter().any(|id| is_page(id)) {
            let changes = Rest {
                words: [new, rest.words].concat(),
                ..rest
            };
            return self.change_page(changes);
        }
        self.state.touched.extend(new.iter().cloned());
        let words = self.context().read(&rest.words)?;
        let mut changes = vec![];
        for id in new {
            let mut words = words.clone();
            if let Some(name) = &rest.text {
                words.props.extend([self.content(&id, name)?]);
            }
            changes.push((id, words));
        }
        changes.retain(|(_, words)| !words.is_empty());
        self.apply(changes)
    }

    fn delete(&mut self, line: &Line) -> Read<()> {
        let mut layers = vec![];
        let mut pages = vec![];
        let mut tokens = vec![];
        let mut collections = vec![];
        for word in words(line.rest())? {
            for part in split(&word, ',')
                .into_iter()
                .filter(|part| !part.is_empty())
            {
                if let Some(name) = part.strip_prefix('$') {
                    tokens.push(find_variable(self.design.editor.document(), name)?);
                } else if is_key(part) || part.starts_with(|c: char| c.is_ascii_digit() || c == '@')
                {
                    for id in self.state.keys.ids(part)? {
                        match id.as_bytes().first() {
                            Some(b'p') => pages.push(id),
                            Some(b's' | b'v') => tokens.push(id),
                            _ => layers.push(id),
                        }
                    }
                } else if is_page(part) {
                    pages.push(part.to_owned());
                } else if ids::read_variable(part).is_some() || ids::read_style(part).is_some() {
                    tokens.push(part.to_owned());
                } else {
                    collections.push(unescaped(&plain(part)));
                }
            }
        }
        if [&layers, &pages, &tokens, &collections]
            .iter()
            .all(|all| all.is_empty())
        {
            return Err("use: delete ID,ID or p2 v3 s4".into());
        }
        if !layers.is_empty() {
            write::delete(self.design, &layers)?;
        }
        for id in pages {
            pages::delete(self.design, &request(json!({ "id": id }))?)?;
        }
        if !tokens.is_empty() || !collections.is_empty() {
            let old = json!({ "ids": tokens, "collections": collections });
            let gone = tokens::delete(self.design, &request(old)?)?;
            for gone in gone.as_array().into_iter().flatten() {
                let count = gone["layers_that_used_it"].as_u64().unwrap_or_default();
                if count > 0 {
                    let name = text(gone, "name");
                    let layers = layers_text(count as usize);
                    let note = format!("{name} was used by {layers}, which keep their look");
                    self.state.notes.push(note);
                }
            }
        }
        Ok(())
    }

    /// Whole scripts, because each one is a single step.
    fn undo(&mut self, line: &Line) -> Read<()> {
        let mut rest = self.read(line)?;
        let count: usize = match rest.words.pop() {
            Some(count) => count.parse().map_err(|_| "use: undo [n]")?,
            None => 1,
        };
        rest.check_empty()?;
        if self.has_changed() || self.is_atomic {
            let text = "undo takes back earlier scripts, so it has to be the first line, and \
                        without all_or_nothing";
            return Err(text.into());
        }
        for done in 0..count {
            if let Err(error) = write::undo(self.design) {
                if done == 0 {
                    return Err(error.into());
                }
                self.state
                    .notes
                    .push(format!("undid {done}, and the rest is not from you"));
                break;
            }
        }
        Ok(())
    }

    fn make_component(&mut self, line: &Line) -> Read<()> {
        let mut rest = self.read(line)?;
        let layers = self
            .state
            .keys
            .ids(&rest.first("component ID : description")?)?;
        rest.check_empty()?;
        let description = rest.text.unwrap_or_default();
        self.make_components(&layers, &description)
    }

    fn make_components(&mut self, layers: &[String], description: &str) -> Read<()> {
        let new = layers.iter();
        let new = new.map(|id| request(json!({ "id": id, "description": description })));
        let new = new.collect::<Result<Vec<_>, _>>()?;
        components::create_components(self.design, &new, true)?;
        Ok(())
    }

    fn make_property(&mut self, line: &Line) -> Read<()> {
        const USAGE: &str = "prop LAYER text|visible|component NAME";
        let mut rest = self.read(line)?;
        let layers = self.state.keys.ids(&rest.first(USAGE)?)?;
        let kind = rest.first(USAGE)?;
        let name = match rest.text.take() {
            Some(name) => name,
            None => {
                let words = std::mem::take(&mut rest.words);
                let words: Vec<_> = words.iter().map(|word| plain(word)).collect();
                words.join(" ")
            }
        };
        rest.check_empty()?;
        let new = layers.iter();
        let new = new.map(|id| request(json!({ "layer": id, "kind": kind, "name": name })));
        let new = new.collect::<Result<Vec<_>, _>>()?;
        components::create_properties(self.design, &new)?;
        Ok(())
    }

    fn make_variants(&mut self, line: &Line) -> Read<()> {
        let rest = self.read(line)?;
        rest.check_empty()?;
        let mut variants = vec![];
        let mut plain_frames = vec![];
        for line in &line.inside {
            let read = || -> Read<(String, Map<String, Value>)> {
                let mut words = words(&line.text)?.into_iter();
                let id = self.state.keys.id(&words.next().unwrap_or_default())?;
                let values = words.map(|word| {
                    let parts = split(&word, '=');
                    let [name, value] = parts[..] else {
                        return Err(format!("cannot read \"{}\". Use NAME=value", start(&word)));
                    };
                    Ok((plain(name), plain(value).into()))
                });
                Ok((id, values.collect::<Result<_, _>>()?))
            };
            let (id, values) = read().map_err(|fault| fault.at(line))?;
            let layer = find(self.design, &id).map_err(|error| Fault::from(error).at(line))?;
            let node = self.design.editor.document().node(layer);
            if node.is_some_and(|node| node.component.is_none()) {
                plain_frames.push(id.clone());
            }
            variants.push(json!({ "id": id, "values": values }));
        }
        if !plain_frames.is_empty() {
            self.make_components(&plain_frames, "")?;
        }
        let new = json!({ "name": rest.text.unwrap_or_default(), "variants": variants });
        let set = components::create_variants(self.design, &request(new)?)?;
        let set = text(&set[0], "id").to_owned();
        self.state.notes.push(format!("set {set}"));
        Ok(())
    }

    fn set_variables(&mut self, line: &Line) -> Read<()> {
        let mut rest = self.read(line)?;
        let name = plain(&rest.first("vars COLLECTION MODE,MODE, and below it NAME VALUE|VALUE")?);
        let modes: Vec<_> = match rest.words.is_empty() {
            true => vec![],
            false => {
                let modes = rest.first("")?;
                let inside = modes
                    .strip_prefix('[')
                    .and_then(|modes| modes.strip_suffix(']'));
                let modes = split(inside.unwrap_or(&modes), ',').into_iter();
                modes.map(plain).collect()
            }
        };
        rest.check_empty()?;
        // The modes have to be there before anything can have a value in them.
        let set = |script: &mut Self, all: Vec<Value>| -> Read<Option<String>> {
            let new = json!({ "collection": name, "modes": modes, "variables": all });
            let made = variables::set_variables(script.design, &request(new)?)?;
            Ok(made[0]["id"].as_str().map(str::to_owned))
        };
        set(self, vec![])?;
        let collections = self.design.editor.document().collections();
        let collection = collections.iter().find(|other| other.name == name);
        let all_modes: Vec<_> = match (collection, modes.is_empty()) {
            (Some(collection), true) => collection
                .modes
                .iter()
                .map(|mode| mode.name.clone())
                .collect(),
            _ => modes.clone(),
        };
        let mut made = vec![];
        for line in &line.inside {
            if let Some(inside) = line.inside.first() {
                return Err(Fault::from("a variable takes no indented lines").at(inside));
            }
            // One after the other, so that each one can follow those above it.
            let new = self.variable(line, &name, &all_modes);
            let done = new.and_then(|new| set(self, vec![new]));
            made.extend(done.map_err(|fault| fault.at(line))?);
        }
        if !made.is_empty() {
            self.state.notes.push(ranges(&made));
        }
        Ok(())
    }

    /// `ink #132E45|#FFF`, with one value for each mode.
    fn variable(&self, line: &Line, collection: &str, modes: &[String]) -> Read<Value> {
        let word = split(&line.text, ' ')[0];
        let name = plain(word);
        let values: Vec<_> = split(line.text[word.len()..].trim(), '|')
            .into_iter()
            .map(str::trim)
            .collect();
        if values.iter().all(|value| value.is_empty()) {
            return Err("a variable needs a value".into());
        }
        if values[0].starts_with('#') && values[0].contains(',') {
            return Err("separate the values of the modes with |".into());
        }
        if values.len() > modes.len() {
            let (values, modes) = (values.len(), modes.len());
            return Err(format!("{values} values but {modes} modes").into());
        }
        let document = self.design.editor.document();
        let kind_of = |id: &str| {
            let variable = ids::read_variable(id).and_then(|id| document.variable(id));
            variable.map(|variable| crate::read::variable_kind(variable.kind))
        };
        let mut all = document.collections().iter();
        let old = all.find(|all| all.name == collection);
        let old = old.and_then(|all| all.variables.iter().find(|variable| variable.name == name));
        let mut kind = old.map(|old| crate::read::variable_kind(old.kind));
        let mut new = Map::new();
        for (mode, value) in modes.iter().zip(values) {
            let (value, own_kind) = match value {
                _ if value.starts_with('$') => {
                    let id = find_variable(document, &value[1..])?;
                    let kind = kind_of(&id);
                    (json!({ "alias": id }), kind)
                }
                // Even a number is a text for a variable with texts.
                _ if has_quotes(value) || kind == Some("text") => {
                    (unescaped(&plain(value)).into(), Some("text"))
                }
                _ if value.starts_with('#') => (self.context().color(value)?.into(), Some("color")),
                "true" | "false" => ((value == "true").into(), Some("boolean")),
                _ => match number(value) {
                    Some(number) => (number, Some("number")),
                    None => (unescaped(value).into(), Some("text")),
                },
            };
            kind = kind.or(own_kind);
            new.insert(mode.clone(), value);
        }
        Ok(json!({ "name": name, "kind": kind, "values": new }))
    }

    fn set_text_style(&mut self, line: &Line) -> Read<()> {
        let (head, name) = cut(line.rest());
        let (words, keys) = without_keys(words(head)?);
        let mut new = self.context().read(&words)?;
        new.check_no_values()?;
        let name = name.ok_or("use: textstyle 16/600 line_height=24 : name")?;
        new.props.insert("name".to_owned(), name.into());
        let set = styles::set_text(self.design, &request(json!({ "styles": [new.props] }))?)?;
        let id = text(&set[0], "id").to_owned();
        self.state.notes.push(match set[0]["warning"].as_str() {
            Some(warning) => format!("{id}: {warning}"),
            None => id.clone(),
        });
        self.name(keys, &id);
        Ok(())
    }

    fn rename(&mut self, line: &Line) -> Read<()> {
        const USAGE: &str = "rename $old : new";
        let mut rest = self.read(line)?;
        let old = rest.first(USAGE)?;
        rest.check_empty()?;
        let id = match old.strip_prefix('$') {
            Some(name) => find_variable(self.design.editor.document(), name)?,
            None => self.state.keys.id(&old)?,
        };
        let name = rest.text.ok_or_else(|| format!("use: {USAGE}"))?;
        // Layers have names as well.
        if let Ok(layer) = find(self.design, &id) {
            let layer = ids::layer(layer);
            let props = Map::from_iter([("name".to_owned(), name.into())]);
            self.update_all(vec![(layer, props)], false)?;
            return Ok(());
        }
        tokens::rename(self.design, &request(json!({ "id": id, "name": name }))?)?;
        Ok(())
    }

    /// Several lines for one layer belong together, and replace what it had before the script.
    fn set_interaction(&mut self, line: &Line) -> Read<()> {
        const USAGE: &str = "on LAYER TRIGGER ACTION";
        let mut words = words(line.rest())?.into_iter();
        let id = self.state.keys.id(&words.next().unwrap_or_default())?;
        let trigger = words.next().ok_or_else(|| format!("use: {USAGE}"))?;
        let all = self.state.interactions.entry(id.clone()).or_default();
        if trigger == "none" {
            all.clear();
        } else {
            let words: Vec<_> = words.collect();
            let new = self.interaction(&trigger, &words)?;
            self.state
                .interactions
                .entry(id.clone())
                .or_default()
                .push(new);
        }
        let new = json!({ "id": id, "interactions": self.state.interactions[&id] });
        prototype::set_interactions(self.design, &request(new)?, true)?;
        self.state.touched.push(id);
        Ok(())
    }

    fn interaction(&self, trigger: &str, words: &[String]) -> Read<Value> {
        let (trigger, about) = trigger.split_once('=').unwrap_or((trigger, ""));
        let mut new = json!({ "trigger": trigger });
        match trigger {
            "key" => new["key"] = plain(about).into(),
            "delay" => new["delay"] = number(about.trim_end_matches("ms")).unwrap_or_default(),
            _ => {}
        }
        let actions = words.split(|word| word == "then");
        let actions = actions.map(|words| self.action(words));
        new["actions"] = actions.collect::<Read<_>>()?;
        Ok(new)
    }

    fn action(&self, words: &[String]) -> Read<Value> {
        let mut words = words.iter();
        let action = words
            .next()
            .ok_or("an action is missing, such as navigate ID")?;
        let mut new = json!({ "action": action });
        let missing = || Fault::from(format!("{action}: something is missing"));
        match action.as_str() {
            "navigate" | "scroll_to" | "swap_overlay" | "change_to" | "open_overlay" => {
                new["target"] = self
                    .state
                    .keys
                    .id(words.next().ok_or_else(missing)?)?
                    .into();
            }
            "open_link" => new["url"] = plain(words.next().ok_or_else(missing)?).into(),
            "set_variable" => {
                let variable = words.next().ok_or_else(missing)?;
                let name = variable.strip_prefix('$').unwrap_or(variable);
                new["variable"] = find_variable(self.design.editor.document(), name)?.into();
                new["to"] = plain(words.next().ok_or_else(missing)?).into();
            }
            "set_mode" => {
                let mode = words.next().ok_or_else(missing)?;
                let parts = split(mode, ':');
                let [collection, mode] = parts[..] else {
                    return Err(format!("{mode}: use set_mode COLLECTION:MODE").into());
                };
                new["collection"] = plain(collection).into();
                new["mode"] = plain(mode).into();
            }
            _ => {}
        }
        let mut transition = Map::new();
        for word in words {
            let duration = word.strip_suffix("ms").and_then(number);
            let (name, value) = word.split_once('=').unwrap_or((word, "true"));
            match name {
                _ if duration.is_some() => {
                    transition.insert("duration".to_owned(), duration.into());
                }
                "instant" | "dissolve" | "move" | "push" | "slide" | "smart" => {
                    transition.insert("kind".to_owned(), name.into());
                }
                "from" => _ = transition.insert("from".to_owned(), value.into()),
                "easing" => _ = transition.insert("easing".to_owned(), easing(value)),
                "place" => new["place"] = value.into(),
                "dims" | "closes_outside" => new[name] = (value != "false").into(),
                _ => return Err(format!("cannot read \"{}\"", start(word)).into()),
            }
        }
        if !transition.is_empty() {
            new["transition"] = transition.into();
        }
        Ok(new)
    }

    fn set_flow(&mut self, line: &Line) -> Read<()> {
        let mut rest = self.read(line)?;
        let screen = self.state.keys.id(&rest.first("flow SCREEN : name")?)?;
        rest.check_empty()?;
        let new = json!({ "screen": screen, "name": rest.text });
        prototype::set_flow(self.design, &request(new)?)?;
        Ok(())
    }

    /// `page : name` creates one, and `page p2 : name` changes it.
    fn page(&mut self, line: &Line) -> Read<()> {
        let (head, name) = cut(line.rest());
        let mut words = words(head)?;
        if words
            .first()
            .is_some_and(|word| is_page(word) || is_key(word) && name.is_none())
        {
            let changes = self.rest(words, name)?;
            return self.change_page(changes);
        }
        let keys;
        (words, keys) = without_keys(words);
        let mut rest = self.rest(words, name)?;
        let name = rest.text.take().ok_or("a new page needs \" : name\"")?;
        let new = json!({ "name": name, "index": rest.index.take() });
        let page = pages::create(self.design, &request(new)?)?;
        let id = text(&page, "id").to_owned();
        self.state.notes.push(id.clone());
        self.name(keys, &id);
        if !rest.words.is_empty() {
            rest.words.insert(0, id);
            self.change_page(rest)?;
        }
        Ok(())
    }

    /// The first word is the page.
    fn change_page(&mut self, mut rest: Rest) -> Read<()> {
        let id = self.state.keys.id(&rest.first("p2 : name")?)?;
        let mut words = self.context().read(&rest.words)?;
        let mut new = json!({ "id": id, "name": rest.text, "index": rest.index });
        if let Some(color) = words.props.remove("fill") {
            new["background"] = color;
        }
        if !words.props.is_empty() || !words.bindings.is_empty() || !words.values.is_empty() {
            return Err(
                "a page only takes index=0, a color, mode=COLLECTION:MODE and a name".into(),
            );
        }
        pages::update(self.design, &request(new)?)?;
        self.set_modes(&id, &words)
    }

    fn chart(&mut self, line: &Line) -> Read<()> {
        let (head, name) = cut(line.rest());
        let (words, keys) = without_keys(words(head)?);
        let mut rest = self.rest(words, name)?;
        let kind = rest.first("chart line|area|bars x,y,w,h #hex values=3,5,8 : name")?;
        let mut new = json!({
            "kind": kind, "name": rest.text, "parent": rest.parent, "index": rest.index,
        });
        let mut others = vec![];
        for word in rest.words {
            match word.split_once('=').unwrap_or((&word, "")) {
                ("values", values) => {
                    let values = numbers(values);
                    new["values"] = values.ok_or("values: use numbers, as in 3,5,8")?.into();
                }
                (name @ ("min" | "max"), value) => {
                    let value = number(value);
                    new[name] = value.ok_or_else(|| format!("{name}: use a number"))?;
                }
                ("smooth", value) => new["smooth"] = (value != "false").into(),
                _ => others.push(word),
            }
        }
        let mut others = self.context().read(&others)?;
        let color = others.props.remove("fill");
        new["color"] = color.ok_or("a chart needs a color, such as #1F6F8B")?;
        for (name, default) in [("x", 0), ("y", 0), ("width", 300), ("height", 150)] {
            let value = others.props.remove(name);
            new[name] = value.unwrap_or_else(|| default.into());
        }
        let made = charts::create(self.design, &request(new)?)?;
        self.finish(text(&made[0], "id"), keys, others)
    }

    fn svg(&mut self, line: &Line) -> Read<()> {
        let svg = svg_parts(line)?;
        let (words, keys) = without_keys(svg.words);
        let import = self.files.get(&key(&svg.name, svg.markup))?;
        let new = json!({ "svg": svg.markup, "name": svg.name, "depth": 0 });
        let (new, others) = self.imported(new, words)?;
        let made = imports::svg(self.design, &request(new)?, import)?;
        let missing = made["missing"].as_array().into_iter().flatten();
        let missing = missing.filter_map(|text| text.as_str().map(str::to_owned));
        self.note_missing(missing.collect());
        self.finish(text(&made["layers"][0], "id"), keys, others)
    }

    fn image(&mut self, line: &Line) -> Read<()> {
        let (source, name) = image_parts(line)?;
        let (words, keys) = without_keys(words(cut(line.rest()).0)?);
        let is_source = |word: &String| plain(word) == source;
        let words = words.into_iter().filter(|word| !is_source(word)).collect();
        let import = self.files.get(&key(&name, &source))?;
        let (mut new, mut others) = self.imported(image_request(&source, &name), words)?;
        for name in ["width", "height"] {
            if let Some(side) = others.props.remove(name) {
                new[name] = side;
            }
        }
        let made = imports::image(self.design, &request(new)?, import)?;
        self.finish(text(&made[0], "id"), keys, others)
    }

    /// Adds the place to the request. The other properties are set later.
    fn imported(&self, mut new: Value, words: Vec<String>) -> Read<(Value, Words)> {
        let rest = self.rest(words, None)?;
        let mut others = self.context().read(&rest.words)?;
        new["parent"] = rest.parent.into();
        new["index"] = rest.index.into();
        for name in ["x", "y"] {
            new[name] = others.props.remove(name).unwrap_or_else(|| 0.into());
        }
        Ok((new, others))
    }

    /// The new layer of a command gets its name for later lines, and its other properties.
    fn finish(&mut self, id: &str, keys: Vec<String>, others: Words) -> Read<()> {
        others.check_no_values()?;
        self.name(keys, id);
        self.state.made.push(id.to_owned());
        self.state.touched.push(id.to_owned());
        match others.is_empty() {
            true => Ok(()),
            false => self.apply(vec![(id.to_owned(), others)]),
        }
    }

    fn look(&mut self, line: &Line) -> Read<()> {
        let mut all = vec![];
        for word in words(&line.text)? {
            let (option, id) = match word.split_once('=') {
                Some((option, id)) if is_key(id) => (format!("{option}="), id),
                _ => (String::new(), word.as_str()),
            };
            all.push(match id.starts_with('@') {
                true => option + &self.state.keys.id(id)?,
                false => word,
            });
        }
        let (text, picture) = look::one(self.design, &all.join(" "))?;
        self.state.notes.push(text);
        self.state.pictures.extend(picture);
        Ok(())
    }
}

/// `curve(0.2,0,0,1)`, `spring(0.5)` or a name.
fn easing(word: &str) -> Value {
    let inside = word.strip_suffix(')').and_then(|word| word.split_once('('));
    let inside = inside.and_then(|(kind, inside)| Some((kind, numbers(inside)?)));
    match inside {
        Some((kind, inside)) => match &inside[..] {
            [one] => json!({ kind: one }),
            all => json!({ kind: all }),
        },
        None => word.into(),
    }
}

/// How the IDs in a copy follow from the old ones, starting with the copy itself.
fn describe_copy(pairs: &[(&str, &str)]) -> String {
    let (from, id) = pairs[0];
    let start = format!("copy {id} of {from}");
    let distance = |from: &str, id: &str| {
        let [from, id] = [from, id].map(|id| id.parse::<i64>().ok());
        id?.checked_sub(from?)
    };
    let mut distances: BTreeMap<Option<i64>, Vec<String>> = BTreeMap::new();
    for (from, id) in &pairs[1..] {
        let same = distances.entry(distance(from, id)).or_default();
        same.push((*from).to_owned());
    }
    let rule = |distance: i64| match distance {
        ..0 => format!("old - {}", -distance),
        _ => format!("old + {distance}"),
    };
    let known: BTreeSet<_> = distances.keys().copied().collect();
    match known.into_iter().collect::<Vec<_>>()[..] {
        [] => start,
        [Some(distance)] => format!("{start}; ID inside = {}", rule(distance)),
        _ => {
            let parts = distances.into_iter().map(|(distance, mut ids)| {
                ids.sort_by_key(|id| id.parse::<u64>().ok());
                let rule = distance.map_or("read it with tree".to_owned(), rule);
                format!("{}: {rule}", ranges(&ids))
            });
            format!(
                "{start}; ID inside = {}",
                parts.collect::<Vec<_>>().join(", ")
            )
        }
    }
}
