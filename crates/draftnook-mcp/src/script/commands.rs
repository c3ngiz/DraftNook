//! The commands of a script. Each one becomes the same request that an agent could send to one
//! of the single tools, so both always check and do the same.

use std::collections::{BTreeMap, BTreeSet};

use draftnook_doc::{Node, NodeId, NodeKind};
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

pub(super) fn is_page(id: &str) -> bool {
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
            "dup" | "copy" | "duplicate" => self.duplicate(line),
            "delete" | "del" | "remove" => self.delete(line),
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
            "shot" | "check" | "tree" | "find" | "help" => self.look(line),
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
            let parent = word.strip_prefix("in=");
            if let Some(parent) = parent.or_else(|| word.strip_prefix("page=")) {
                rest.parent = Some(self.context().id(parent)?);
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

    /// `page Archive` means `page : Archive`.
    fn late_name(rest: &mut Vec<String>, name: Option<String>) -> Option<String> {
        name.or_else(|| {
            let is_name = |word: &String| {
                has_quotes(word) || word.chars().all(|c| c.is_alphabetic() || c == '_')
            };
            let at = rest.iter().position(is_name)?;
            Some(unescaped(&plain(&rest.remove(at))))
        })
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
        let parent = self.context().id(&rest.first(USAGE)?)?;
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
            Some((rest, id)) if !id.contains(' ') => (rest, Some(self.context().id(id)?)),
            // A name with spaces. If there is no such layer, all of it is the new text.
            Some((rest, name)) if self.context().id(name).is_ok() => {
                (rest, Some(self.context().id(name)?))
            }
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
            let updates = found
                .iter()
                .map(|id| (ids::layer(*id), look.recolored(self.design, *id, &color)));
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
        let is_quoted = has_quotes(old);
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
        rest.words
            .retain(|word| !matches!(&**word, "into" | "to" | "in" | "last"));
        if let Some(last) = rest.words.last_mut().filter(|last| *last == "first") {
            *last = "0".to_owned();
        }
        let layers = self.context().ids(&rest.first(USAGE)?)?;
        let parent = match rest.parent.take() {
            Some(parent) => parent,
            None => self.context().id(&rest.first(USAGE)?)?,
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
        let sources = self.context().ids(&source)?;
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
            let note = describe_copy(&pairs, keys.first());
            self.state.notes.extend((!note.is_empty()).then_some(note));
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
                    for id in self.context().ids(part)? {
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
            let text = "undo takes back a whole earlier script, so it must be the first line. \
                        Sent now, it takes back all of this one. To take back one line, change \
                        the layer again";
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

    /// `component 104 Label=105 Icon=106.visible : Name`
    fn make_component(&mut self, line: &Line) -> Read<()> {
        let mut rest = self.read(line)?;
        let layers = rest.first("component ID Label=LAYER : name")?;
        let layers = self.context().ids(&layers)?;
        let mut description = String::new();
        let mut properties = vec![];
        for word in &rest.words {
            let parts = split(word, '=');
            let [name, value] = parts[..] else {
                return Err(format!("cannot read \"{}\"", start(word)).into());
            };
            if name == "description" {
                description = unescaped(&plain(value));
                continue;
            }
            let (value, kind) = match value.rsplit_once('.') {
                Some((value, kind @ ("text" | "visible" | "component"))) => (value, Some(kind)),
                _ => (value, None),
            };
            let layer = self.context().id(value)?;
            let id = find(self.design, &layer)?;
            let document = self.design.editor.document();
            let is_text = || {
                let node = document.node(id);
                node.is_some_and(|node| matches!(node.kind, NodeKind::Text(_)))
            };
            let kind = match kind {
                Some(kind) => kind,
                None if document.instance(id).is_some() => "component",
                None if is_text() => "text",
                None => "visible",
            };
            let name = unescaped(&plain(name));
            properties.push(request(
                json!({ "layer": layer, "kind": kind, "name": name }),
            )?);
        }
        self.make_components(&layers, &description)?;
        if !properties.is_empty() {
            components::create_properties(self.design, &properties)?;
        }
        if let Some(name) = rest.text {
            let props = Map::from_iter([("name".to_owned(), name.into())]);
            let updates = layers.into_iter().map(|id| (id, props.clone()));
            self.update_all(updates.collect(), false)?;
        }
        Ok(())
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
        let layers = self.context().ids(&rest.first(USAGE)?)?;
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
        let mut rest = self.read(line)?;
        rest.text = Self::late_name(&mut rest.words, rest.text);
        rest.check_empty()?;
        let mut variants = vec![];
        let mut plain_frames = vec![];
        for line in &line.inside {
            let read = || -> Read<(String, Map<String, Value>)> {
                let mut words = words(&line.text)?.into_iter();
                let id = self.context().id(&words.next().unwrap_or_default())?;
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
        const BINDS: [&str; 3] = ["bind_colors=", "bind=", "apply="];
        let mut rest = self.read(line)?;
        let users = rest
            .words
            .iter()
            .position(|word| BINDS.iter().any(|bind| word.starts_with(bind)));
        let users = users.map(|at| rest.words.remove(at));
        // `vars Space space/card=16` has its variable in the same line.
        let (single, others) = rest.words.into_iter().partition(|word| word.contains('='));
        rest.words = others;
        let single: Vec<String> = single;
        let single = single
            .iter()
            .map(|word| line.alone(word.replacen('=', " ", 1)));
        let inside: Vec<_> = single.chain(line.inside.iter().cloned()).collect();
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
        let set = |script: &mut Self, all: Vec<Value>| -> Read<()> {
            let new = json!({ "collection": name, "modes": modes, "variables": all });
            variables::set_variables(script.design, &request(new)?)?;
            Ok(())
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
        for line in &inside {
            if let Some(inside) = line.inside.first() {
                return Err(Fault::from("a variable takes no indented lines").at(inside));
            }
            // One after the other, so that each one can follow those above it.
            let new = self.variable(line, &name, &all_modes);
            let done = new.and_then(|new| set(self, vec![new]));
            done.map_err(|fault| fault.at(line))?;
        }
        if let Some(users) = users {
            let users = users.split_once('=').map_or("", |(_, users)| users);
            // `ids` knows no pages.
            let ids = match self.context().id(users) {
                Ok(id) => vec![id],
                Err(fault) => match users.contains(',') {
                    true => self.context().ids(users)?,
                    false => return Err(fault),
                },
            };
            for id in ids {
                self.apply_colors(&inside, &id)?;
            }
        }
        Ok(())
    }

    /// Lets the colors in a layer follow those of the new variables that are equal now.
    fn apply_colors(&mut self, variables: &[Line], id: &str) -> Read<()> {
        let mut count = 0;
        for line in variables {
            let words = split(&line.text, ' ');
            let value = words.get(1).map_or("", |value| split(value, '|')[0]);
            if !value.starts_with('#') {
                continue;
            }
            let look = Look::read(self.design, &[value.to_owned()])?;
            let new = format!("${}", words[0]);
            for in_instances in [false, true] {
                let all = self.replaceable(Some(id), in_instances)?;
                count += self.replace_look(&look, &new, &all, in_instances)?.len();
            }
        }
        self.state.notes.push(match count {
            0 => format!("no color in {id} is equal to one of these"),
            _ => format!("{count} colors bound"),
        });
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
        let (mut words, keys) = without_keys(words(head)?);
        let name = Self::late_name(&mut words, name);
        let mut new = self.context().read(&words)?;
        new.check_no_values()?;
        let name = name.ok_or("use: textstyle 16/600 line_height=24 : name")?;
        new.props.insert("name".to_owned(), name.into());
        let set = styles::set_text(self.design, &request(json!({ "styles": [new.props] }))?)?;
        let id = text(&set[0], "id").to_owned();
        if let Some(warning) = set[0]["warning"].as_str() {
            self.state.notes.push(format!("{id}: {warning}"));
        }
        self.name(keys, &id);
        Ok(())
    }

    fn rename(&mut self, line: &Line) -> Read<()> {
        const USAGE: &str = "rename $old : new";
        let mut rest = self.read(line)?;
        let old = rest.first(USAGE)?;
        // `rename 12 Checkout`
        if rest.text.is_none() && !rest.words.is_empty() {
            let name = rest.words.join(" ");
            rest.words.clear();
            rest.text = Some(unescaped(&plain(&name)));
        }
        rest.check_empty()?;
        let id = match old.strip_prefix('$') {
            Some(name) => find_variable(self.design.editor.document(), name)?,
            None => self.context().id(&old)?,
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

    /// Replaces what the layer did before the script on the same trigger. The rest stays.
    fn set_interaction(&mut self, line: &Line) -> Read<()> {
        const USAGE: &str = "on LAYER TRIGGER ACTION";
        let mut words = words(line.rest())?.into_iter().peekable();
        let id = self.context().id(&words.next().unwrap_or_default())?;
        let mut trigger = words.next().ok_or_else(|| format!("use: {USAGE}"))?;
        // `key Escape` and `delay 800`.
        if matches!(&*trigger, "key" | "delay") {
            let about = words.next().unwrap_or_default();
            trigger += &format!("={about}");
        }
        let mut all = match self.state.interactions.get(&id) {
            Some(all) => all.clone(),
            None => {
                let shown = find(self.design, &id)?;
                let document = self.design.editor.document();
                let old = document
                    .node(shown)
                    .map_or(&[][..], |node| &node.interactions);
                // What cannot be described stops the change below, with a reason.
                let old = prototype::describe(document, old).unwrap_or_default();
                let old = serde_json::to_value(old).unwrap_or_default();
                let old = old.as_array().cloned().unwrap_or_default();
                old.into_iter().map(|old| (old, false)).collect()
            }
        };
        if trigger == "none" {
            all.clear();
        } else {
            let words: Vec<_> = words.collect();
            let new = self.interaction(&trigger, &words)?;
            let is_same = |old: &Value| {
                let fields = ["trigger", "key", "delay"];
                fields
                    .iter()
                    .all(|field| match (&old[*field], &new[*field]) {
                        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
                        (a, b) => a == b,
                    })
            };
            all.retain(|(old, is_new)| *is_new || !is_same(old));
            all.push((new, true));
        }
        let interactions: Vec<_> = all.iter().map(|(one, _)| one).collect();
        let new = json!({ "id": id, "interactions": interactions });
        prototype::set_interactions(self.design, &request(new)?, true)?;
        self.state.interactions.insert(id.clone(), all);
        self.state.linked.push(id);
        Ok(())
    }

    fn interaction(&self, trigger: &str, words: &[String]) -> Read<Value> {
        let (trigger, about) = trigger.split_once('=').unwrap_or((trigger, ""));
        let trigger = match trigger {
            "tap" | "on_click" => "click",
            "mouseenter" => "mouse_enter",
            "mouseleave" => "mouse_leave",
            "after" => "delay",
            trigger => trigger,
        };
        if !about.is_empty() && !matches!(trigger, "key" | "delay") {
            return Err(format!("{trigger} takes no value").into());
        }
        let about = if about == "Esc" { "Escape" } else { about };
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
        let first = words.first();
        let first = first.ok_or("an action is missing, such as navigate ID")?;
        let action = match &*first.replace('-', "_") {
            // Only an ID is the screen to go to.
            _ if self.context().id(first).is_ok() => "navigate".to_owned(),
            "navigate" if words[1..].iter().any(|word| word == "overlay") => {
                "open_overlay".to_owned()
            }
            "goto" | "go_to" | "go" | "link" => "navigate".to_owned(),
            "variant" | "swap" | "set_variant" | "change_variant" => "change_to".to_owned(),
            "overlay" | "open" | "show_overlay" => "open_overlay".to_owned(),
            "close" => "close_overlay".to_owned(),
            "go_back" => "back".to_owned(),
            own => own.to_owned(),
        };
        let skipped = usize::from(self.context().id(first).is_err());
        let mut words = words[skipped..].iter().filter(|word| *word != "overlay");
        let is_overlay = action == "open_overlay";
        let mut new = json!({ "action": action });
        let missing = || Fault::from(format!("{action}: something is missing"));
        match action.as_str() {
            "navigate" | "scroll_to" | "swap_overlay" | "change_to" | "open_overlay" => {
                let target = self.context().id(words.next().ok_or_else(missing)?)?;
                let document = self.design.editor.document();
                let set = find(self.design, &target).ok();
                let set = set.and_then(|target| document.set_of(target));
                // A variant is no screen, so there is only one thing that this can mean.
                if action == "navigate" && set.is_some() {
                    new["action"] = "change_to".into();
                }
                new["target"] = target.into();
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
        let words = words.map(|word| match word.split_once('/') {
            Some(("slide" | "push" | "move" | "dissolve", _)) => {
                Err(format!("{word}: use one of slide, push, move, dissolve"))
            }
            _ => Ok(word),
        });
        let words = words.collect::<Result<Vec<_>, _>>()?;
        let words = words.into_iter();
        let mut transition = Map::new();
        let all_words: Vec<_> = words.clone().collect();
        for word in words {
            let duration = word.strip_prefix("duration=").unwrap_or(word);
            let seconds = duration.strip_suffix('s').and_then(number);
            let seconds = seconds.and_then(|seconds| seconds.as_f64());
            let duration = duration.strip_suffix("ms").and_then(number);
            let duration = duration.or_else(|| seconds.map(|seconds| json!(seconds * 1000.0)));
            let (name, value) = word.split_once('=').unwrap_or((word, "true"));
            // A side alone is where the screen comes from, or where an overlay is.
            let is_side = matches!(
                word.as_str(),
                "left" | "right" | "top" | "bottom" | "center"
            );
            let slides = transition
                .get("kind")
                .is_some_and(|kind| matches!(kind.as_str(), Some("move" | "push" | "slide")));
            let (name, value) = match name {
                _ if is_side && is_overlay && !slides => ("place", word.as_str()),
                _ if is_side => ("from", word.as_str()),
                "from" if is_overlay && words_have_no_move(&all_words) => ("place", value),
                "position" => ("place", value),
                name => (name, value),
            };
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
        let screen = self.context().id(&rest.first("flow SCREEN : name")?)?;
        rest.text = Self::late_name(&mut rest.words, rest.text);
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
        let name = Self::late_name(&mut words, name);
        let mut rest = self.rest(words, name)?;
        let name = rest.text.take().ok_or("a new page needs \" : name\"")?;
        let new = json!({ "name": name, "index": rest.index.take() });
        let page = pages::create(self.design, &request(new)?)?;
        let id = text(&page, "id").to_owned();
        if keys.is_empty() {
            self.state.notes.push(id.clone());
        }
        self.name(keys, &id);
        if !rest.words.is_empty() {
            rest.words.insert(0, id);
            self.change_page(rest)?;
        }
        Ok(())
    }

    /// The first word is the page.
    fn change_page(&mut self, mut rest: Rest) -> Read<()> {
        let id = self.context().id(&rest.first("p2 : name")?)?;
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
        // It can also come after the place.
        let kind_of = |word: &String| {
            let word = word.strip_prefix("type=").unwrap_or(word);
            let word = word.strip_prefix("kind=").unwrap_or(word);
            let kinds = ["line", "area", "bars"].into_iter();
            kinds.chain(["bar"]).find(|kind| *kind == word)
        };
        let kind = match rest.words.iter().find_map(kind_of) {
            Some("bar") => "bars",
            Some(kind) => kind,
            None => "line",
        };
        rest.words.retain(|word| kind_of(word).is_none());
        // `chart line : 3,8,5` has the values where others have a name.
        let has_values = |word: &String| {
            word.starts_with("values=")
                || word.starts_with("data=")
                || numbers(word).is_some_and(|all| all.len() > 4)
        };
        if let Some(text) = rest
            .text
            .take_if(|text| numbers(text).is_some_and(|all| all.len() > 1))
        {
            match rest.words.iter().any(has_values) {
                true => rest.text = Some(text),
                false => rest.words.push(format!("values={text}")),
            }
        }
        // After a place, or instead of one, a second list can only be the values.
        let is_list = |word: &String| numbers(word).is_some_and(|all| all.len() > 1);
        let lists: Vec<_> = (0..rest.words.len())
            .filter(|at| is_list(&rest.words[*at]))
            .collect();
        if !rest.words.iter().any(has_values) {
            match lists[..] {
                [_, last] => rest.words[last] = format!("values={}", rest.words[last]),
                // Neither a place nor a place with a size.
                [one] if numbers(&rest.words[one]).is_some_and(|all| all.len() == 3) => {
                    rest.words[one] = format!("values={}", rest.words[one]);
                }
                _ => return Err("the values are missing".into()),
            }
        }
        let mut new = json!({
            "kind": kind, "name": rest.text, "parent": rest.parent, "index": rest.index,
        });
        let mut others = vec![];
        for word in rest.words {
            match word.split_once('=').unwrap_or((&word, "")) {
                ("values" | "data", values) => {
                    let values = numbers(values);
                    new["values"] = values.ok_or("values: use numbers, as in 3,5,8")?.into();
                }
                (name @ ("min" | "max"), value) => {
                    let value = number(value);
                    new[name] = value.ok_or_else(|| format!("{name}: use a number"))?;
                }
                ("smooth", value) => new["smooth"] = (value != "false").into(),
                // More than a place and a size.
                _ if numbers(&word).is_some_and(|all| all.len() > 4) => {
                    new["values"] = numbers(&word).unwrap_or_default().into();
                }
                _ => others.push(word),
            }
        }
        let mut others = self.context().read(&others)?;
        let color = others.props.remove("fill");
        new["color"] = color.unwrap_or_else(|| "#107758".into());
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
        let id = text(&made["layers"][0], "id");
        self.tell_order(id);
        self.finish(id, keys, others)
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
        let id = text(&made[0], "id");
        self.tell_order(id);
        self.finish(id, keys, others)
    }

    /// Adds the place to the request. The other properties are set later.
    fn imported(&self, mut new: Value, mut words: Vec<String>) -> Read<(Value, Words)> {
        // `svg 12 <svg ...>` can only mean the layer that it goes into.
        if let Some(first) = words.first_mut()
            && first.bytes().all(|b| b.is_ascii_digit())
        {
            *first = format!("in={first}");
        }
        let rest = self.rest(words, None)?;
        let mut others = self.context().read(&rest.words)?;
        new["parent"] = rest.parent.into();
        new["index"] = rest.index.into();
        for name in ["x", "y"] {
            new[name] = others.props.remove(name).unwrap_or_else(|| 0.into());
        }
        Ok((new, others))
    }

    /// Where a new layer comes is easy to miss when a layout ignores its place.
    fn tell_order(&mut self, id: &str) {
        let document = self.design.editor.document();
        let Some(node) = ids::read_layer(id).and_then(|id| document.node(id)) else {
            return;
        };
        let around = node.parent.node().and_then(|around| document.node(around));
        let around = around.filter(|around| around.layout.is_some() && around.children.len() > 1);
        let is_last = |around: &&Node| around.children.last() == ids::read_layer(id).as_ref();
        if let Some(around) = around.filter(is_last) {
            let first = ids::layer(around.children[0]);
            self.state.notes.push(format!(
                "{id} comes last, after {first}; index=0 puts it first"
            ));
        }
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
        let (mut text, picture) = match line.text.as_str() {
            "shot" => {
                let touched = [&self.state.touched[..], &self.state.linked].concat();
                look::shot_of(self.design, &touched)?
            }
            text => look::one(self.design, text, &self.state.keys)?,
        };
        // The picture only shows the result here, and nobody measures in it.
        if picture.is_some() {
            text.clear();
        }
        if !text.is_empty() && !self.state.notes.contains(&text) {
            self.state.notes.push(text);
        }
        self.state.pictures.extend(picture);
        Ok(())
    }
}

/// Without one of these, an overlay does not come from a side.
fn words_have_no_move(words: &[&String]) -> bool {
    let moves = |word: &&String| matches!(word.as_str(), "move" | "push" | "slide");
    !words.iter().any(moves)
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

/// How the IDs in a copy follow from the old ones, starting with the copy itself. `key` is its
/// `@name`, which the answer explains anyway.
fn describe_copy(pairs: &[(&str, &str)], key: Option<&String>) -> String {
    let (_, id) = pairs[0];
    let start = key.map_or_else(|| format!("copy {id}"), |key| format!("@{key}"));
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
        ..0 => format!("{distance}"),
        _ => format!("+{distance}"),
    };
    let known: BTreeSet<_> = distances.keys().copied().collect();
    match known.into_iter().collect::<Vec<_>>()[..] {
        [] if key.is_some() => String::new(),
        [] => start,
        [Some(distance)] => format!("{start}: IDs {}", rule(distance)),
        _ => {
            let parts = distances.into_iter().map(|(distance, mut ids)| {
                ids.sort_by_key(|id| id.parse::<u64>().ok());
                let rule = distance.map_or("read it with tree".to_owned(), rule);
                format!("{}: {rule}", ranges(&ids))
            });
            format!("{start}: IDs {}", parts.collect::<Vec<_>>().join(", "))
        }
    }
}
