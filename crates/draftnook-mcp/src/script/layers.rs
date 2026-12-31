//! The lines of a script that create and change layers.

use draftnook_doc::NodeKind;
use draftnook_doc::kurbo::Point;
use serde_json::{Map, Value, json};

use super::files::{file_parts, key};
use super::parse::{Fault, Line, Read, cut, is_key, words};
use super::props::Words;
use super::{Script, request};
use crate::commit::{find_holder, index_in};
use crate::read::{find, start};
use crate::write::{self, NewLayer, Update};
use crate::{ids, instances, scene, variables};

/// The kind of a layer that a line creates.
fn kind(word: &str) -> Option<&str> {
    Some(match word {
        "rect" => "rectangle",
        "frame" | "group" | "section" | "text" | "rectangle" | "ellipse" | "line" | "star"
        | "polygon" | "instance" => word,
        _ => return None,
    })
}

pub(super) fn creates_layer(word: &str) -> bool {
    kind(word).is_some() || word == "file"
}

/// These need a finished parent, so they come after it, at their place among its children.
fn comes_later(word: &str) -> bool {
    matches!(word, "chart" | "svg" | "image" | "on")
}

/// What remains to be done for a new layer once it has an ID.
struct Planned<'a> {
    keys: Vec<String>,
    words: Words,
    /// The lines inside that come later, and their place among the children.
    later: Vec<(&'a Line, usize)>,
}

struct PlannedFile {
    /// Where the script names it.
    line: usize,
    keys: Vec<String>,
    parent: Option<usize>,
    index: usize,
    point: Point,
    name: String,
    /// The key in `Files`.
    source: String,
}

#[derive(Default)]
struct Plan<'a> {
    layers: Vec<Planned<'a>>,
    files: Vec<PlannedFile>,
}

impl Script<'_, '_> {
    /// Creates the layers of these lines as one step.
    pub fn create(
        &mut self,
        lines: &[Line],
        parent: Option<&str>,
        index: Option<usize>,
    ) -> Read<()> {
        let mut plan = Plan::default();
        let mut later = vec![];
        let layers = self.siblings(lines, None, &mut plan, &mut later)?;
        let holder = match parent {
            Some(parent) => parent.to_owned(),
            None => ids::page(self.design.editor.page()),
        };
        let first = match index {
            Some(index) => index,
            None => {
                let holder = find_holder(self.design, Some(&holder))?;
                index_in(self.design, holder, None)?
            }
        };
        if !layers.is_empty() || !plan.files.is_empty() {
            self.insert(&layers, &plan, &holder, first)?;
        }
        for (line, place) in later {
            self.later(line, &holder, first + place)
                .map_err(|fault| fault.at(line))?;
        }
        Ok(())
    }

    fn insert(&mut self, layers: &[NewLayer], plan: &Plan, parent: &str, index: usize) -> Read<()> {
        let mut places = vec![];
        for file in &plan.files {
            let import = self.files.get(&file.source).map_err(|text| Fault {
                line: Some(file.line),
                text,
            })?;
            places.push(scene::Place {
                parent: file.parent,
                index: file.index,
                point: file.point,
                name: file.name.clone(),
                import,
            });
        }
        let new = scene::insert(self.design, Some(parent), Some(index), layers, places)?;
        let layer_ids: Vec<_> = new.native.iter().map(|id| ids::layer(*id)).collect();
        if layer_ids.len() != plan.layers.len() {
            return Err("the new layers do not fit the script".into());
        }
        for (file, ids) in plan.files.iter().zip(&new.files) {
            let ids: Vec<_> = ids.iter().map(|id| ids::layer(*id)).collect();
            for key in &file.keys {
                self.state.keys.ids.insert(key.clone(), ids[0].clone());
            }
            self.state.touched.push(ids[0].clone());
            self.state.contents.extend(ids);
        }
        self.note_missing(new.missing.iter().map(|text| (*text).to_owned()).collect());
        for (new, id) in plan.layers.iter().zip(&layer_ids) {
            for key in &new.keys {
                self.state.keys.ids.insert(key.clone(), id.clone());
            }
            self.state.touched.push(id.clone());
            self.state.made.push(id.clone());
        }
        let ids = layer_ids.iter().zip(&plan.layers);
        self.follow(ids.clone().map(|(id, new)| (id.as_str(), &new.words)))?;
        self.warn_about_fonts(&layer_ids);
        for (id, new) in ids {
            for (line, place) in &new.later {
                self.later(line, id, *place)
                    .map_err(|fault| fault.at(line))?;
            }
        }
        Ok(())
    }

    /// Runs a line that is indented below a layer, and is a command.
    fn later(&mut self, line: &Line, parent: &str, index: usize) -> Read<()> {
        let word = line.first_word();
        let text = match word {
            "on" => format!("on {parent} {}", line.rest()),
            _ => format!("{word} in={parent} index={index} {}", line.rest()),
        };
        self.command(&Line {
            text,
            ..line.clone()
        })
    }

    /// Reads lines that become the children of one layer, or of `parent` in `create`.
    fn siblings<'a>(
        &self,
        lines: &'a [Line],
        parent: Option<usize>,
        plan: &mut Plan<'a>,
        later: &mut Vec<(&'a Line, usize)>,
    ) -> Read<Vec<NewLayer>> {
        let mut layers = vec![];
        // The later ones are not there yet when the files get their places.
        let mut count = 0;
        let mut place = 0;
        for line in lines {
            let word = line.first_word();
            if comes_later(word) {
                later.push((line, place));
                place += usize::from(word != "on");
                continue;
            }
            place += 1;
            if word == "file" {
                let file = self.file(line, parent, count);
                plan.files.push(file.map_err(|fault| fault.at(line))?);
            } else {
                let layer = self.layer(line, plan);
                layers.push(layer.map_err(|fault| fault.at(line))?);
            }
            count += 1;
        }
        Ok(layers)
    }

    fn file(&self, line: &Line, parent: Option<usize>, index: usize) -> Read<PlannedFile> {
        let (words, keys) = without_keys(words(cut(line.rest()).0)?);
        let (file, name) = file_parts(line)?;
        let words = self.context().read(&words[1..])?;
        let at = [words.number("x"), words.number("y")].map(Option::unwrap_or_default);
        if words.props.keys().any(|name| name != "x" && name != "y") || words.props.len() > 2 {
            return Err("a file takes only x,y : name".into());
        }
        Ok(PlannedFile {
            line: line.number,
            keys,
            parent,
            index,
            point: Point::new(at[0], at[1]),
            source: key(&name, &file),
            name,
        })
    }

    fn layer<'a>(&self, line: &'a Line, plan: &mut Plan<'a>) -> Read<NewLayer> {
        let (head, text) = cut(&line.text);
        let mut words = words(head)?;
        let word = words.remove(0);
        let kind = kind(&word)
            .ok_or_else(|| format!("there is no command or kind \"{}\"", start(&word)))?;
        let is_instance = kind == "instance";
        // A component can have such a name as well.
        let component = match is_instance {
            true if words.is_empty() => return Err("use: instance COMPONENT x,y : name".into()),
            true => Some(self.state.keys.id(&words.remove(0))?),
            false => None,
        };
        let (words, keys) = without_keys(words);
        let mut read = Words::default();
        if kind == "text"
            && let Some(all_texts) = self.styles.get("text")
        {
            read.add(all_texts.clone());
        }
        read.add(self.context().read(&words)?);
        if let Some(text) = text {
            let name = if kind == "text" { "text" } else { "name" };
            read.props.insert(name.to_owned(), text.into());
        } else if kind == "text" && !read.props.contains_key("text") {
            return Err("a text needs \" : content\"".into());
        }
        let mut new = json!({ "kind": kind, "props": read.props });
        if let Some(component) = component {
            new["component"] = component.into();
            new["values"] = Value::Object(std::mem::take(&mut read.values));
            new["inside"] = self.inside_instance(&line.inside)?.into();
        }
        read.check_no_values()?;
        let mut layer: NewLayer = request(new)?;
        let number = plan.layers.len();
        plan.layers.push(Planned {
            keys,
            words: read,
            later: vec![],
        });
        let is_interaction = |line: &&Line| line.first_word() == "on";
        if is_instance {
            let interactions = line.inside.iter().filter(is_interaction);
            plan.layers[number].later = interactions.map(|line| (line, 0)).collect();
            return Ok(layer);
        }
        let can_hold = matches!(kind, "frame" | "group" | "section");
        if let Some(inside) = line.inside.iter().find(|line| !is_interaction(line))
            && !can_hold
        {
            let text = format!("{word} cannot contain layers; check the indentation");
            return Err(Fault::from(text).at(inside));
        }
        let mut later = vec![];
        let files = plan.files.len();
        layer.children = self.siblings(&line.inside, Some(number), plan, &mut later)?;
        layer.has_assets = plan.files.len() > files;
        plan.layers[number].later = later;
        Ok(layer)
    }

    /// The lines below an instance change the layers inside of it.
    fn inside_instance(&self, lines: &[Line]) -> Read<Vec<Value>> {
        let mut all = vec![];
        for line in lines.iter().filter(|line| line.first_word() != "on") {
            let read = || -> Read<Value> {
                let (head, text) = cut(&line.text);
                let mut words = words(head)?;
                let id = self.state.keys.id(&words.remove(0))?;
                let mut read = self.context().read(&words)?;
                read.check_no_values()?;
                if !read.bindings.is_empty() || !read.modes.is_empty() {
                    let text = "variables and modes of a layer in an instance need its own ID: \
                                create the instance first, and look at it with tree";
                    return Err(text.into());
                }
                if let Some(inside) = line.inside.first() {
                    return Err(Fault::from("an instance takes no new layers").at(inside));
                }
                if let Some(text) = text {
                    read.props.insert("text".to_owned(), text.into());
                }
                Ok(json!({ "id": id, "props": read.props }))
            };
            all.push(read().map_err(|fault| fault.at(line))?);
        }
        Ok(all)
    }

    /// Changes the layers of these lines as one step.
    pub fn change(&mut self, lines: &[Line]) -> Read<()> {
        let mut all = vec![];
        for line in lines {
            all.extend(self.changes(line).map_err(|fault| fault.at(line))?);
        }
        self.apply(all)
    }

    /// Gives each layer what these words say.
    pub fn apply(&mut self, all: Vec<(String, Words)>) -> Read<()> {
        let mut updates: Vec<(&str, Map<String, Value>)> = vec![];
        for (id, words) in all.iter().filter(|(_, words)| !words.props.is_empty()) {
            // Two updates of one layer in a request would take back each other.
            match updates.iter_mut().find(|(other, _)| other == id) {
                Some((_, props)) => props.extend(words.props.clone()),
                None => updates.push((id, words.props.clone())),
            }
        }
        if !updates.is_empty() {
            let changed: Vec<_> = updates.iter().map(|(id, _)| (*id).to_owned()).collect();
            let updates = updates.into_iter();
            let updates = updates.map(|(id, props)| request(json!({ "id": id, "props": props })));
            let updates = updates.collect::<Result<Vec<Update>, _>>()?;
            write::update(self.design, &updates, false, true)?;
            self.warn_about_fonts(&changed);
        }
        self.follow(all.iter().map(|(id, words)| (id.as_str(), words)))?;
        for (id, words) in all {
            if !words.values.is_empty() {
                let new = json!({ "id": id, "values": words.values, "depth": 0 });
                instances::set_variant(self.design, &request(new)?)?;
            }
            self.state.touched.push(id);
        }
        Ok(())
    }

    /// What comes after ` : ` is what a text says, and the name of everything else.
    pub fn content(&self, id: &str, content: &str) -> Read<(String, Value)> {
        let layer = find(self.design, id)?;
        let node = self.design.editor.document().node(layer);
        let is_text = node.is_some_and(|node| matches!(node.kind, NodeKind::Text(_)));
        let name = if is_text { "text" } else { "name" };
        Ok((name.to_owned(), content.into()))
    }

    fn changes(&self, line: &Line) -> Read<Vec<(String, Words)>> {
        let (head, text) = cut(&line.text);
        let mut words = words(head)?;
        let ids = self.state.keys.ids(&words.remove(0))?;
        // A line from `tree` also says the kind, and the component of an instance.
        if words.first().is_some_and(|word| is_shown_kind(word)) {
            let kind = words.remove(0);
            let is_id = |word: &String| word.bytes().all(|b| b.is_ascii_digit());
            if kind == "instance" && words.first().is_some_and(is_id) {
                words.remove(0);
            }
        }
        if let Some(inside) = line.inside.first() {
            let text = "to add layers inside, use \"in ID\" and indent them below";
            return Err(Fault::from(text).at(inside));
        }
        let read = self.context().read(&words)?;
        if read.is_empty() && text.is_none() {
            return Err("nothing to change".into());
        }
        let document = self.design.editor.document();
        let mut all = vec![];
        for id in ids {
            let layer = find(self.design, &id)?;
            let mut words = read.clone();
            if let Some(text) = &text {
                words.props.extend([self.content(&id, text)?]);
            }
            if document.instance(layer).is_none() {
                words.check_no_values()?;
            }
            all.push((id, words));
        }
        Ok(all)
    }

    /// Lets layers follow variables, and shows them in another mode.
    fn follow<'a>(&mut self, all: impl Iterator<Item = (&'a str, &'a Words)> + Clone) -> Read<()> {
        let bindings = all.clone().flat_map(|(id, words)| {
            words.bindings.iter().map(move |(property, variable)| {
                json!({ "id": id, "property": property, "variable": variable })
            })
        });
        let bindings = bindings.map(request).collect::<Result<Vec<_>, _>>()?;
        if !bindings.is_empty() {
            variables::bind_variables(self.design, &bindings)?;
        }
        for (id, words) in all {
            self.set_modes(id, words)?;
        }
        Ok(())
    }

    pub fn set_modes(&mut self, id: &str, words: &Words) -> Read<()> {
        for (collection, mode) in &words.modes {
            let new = json!({ "id": id, "collection": collection, "mode": mode });
            variables::set_mode(self.design, &request(new)?, true)?;
        }
        Ok(())
    }
}

/// The kinds in the answers of `tree` that can also be a word in a line.
fn is_shown_kind(word: &str) -> bool {
    kind(word).is_some()
        || matches!(
            word,
            "component"
                | "component_set"
                | "boolean_group"
                | "path"
                | "sticky"
                | "diagram_shape"
                | "connector"
                | "table"
                | "code"
        )
}

/// Takes the `@name` out of the words, without the `@`.
pub(super) fn without_keys(words: Vec<String>) -> (Vec<String>, Vec<String>) {
    let (keys, words): (Vec<_>, Vec<_>) = words.into_iter().partition(|word| is_key(word));
    let keys = keys.iter().map(|key| key[1..].to_owned()).collect();
    (words, keys)
}
