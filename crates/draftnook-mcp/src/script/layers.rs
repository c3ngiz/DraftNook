//! The lines of a script that create and change layers.

use draftnook_doc::kurbo::{Point, Size};
use draftnook_doc::{NodeId, NodeKind};
use draftnook_import::Import;
use serde_json::{Map, Value, json};

use super::files::{file_parts, is_file, key};
use super::parse::{Fault, Line, Place, Read, cut, is_key, plain, words};
use super::props::{Words, numbers};
use super::{Script, look, request};
use crate::commit::{find_holder, index_in};
use crate::read::{find, start};
use crate::write::{self, NewLayer, Update};
use crate::{ids, instances, scene, variables};

/// The kind of a layer that a line creates.
fn kind(word: &str) -> Option<&str> {
    Some(match word {
        "rect" => "rectangle",
        "circle" => "ellipse",
        "frame" | "group" | "section" | "text" | "rectangle" | "ellipse" | "line" | "star"
        | "polygon" | "instance" => word,
        _ => return None,
    })
}

pub(super) fn creates_layer(line: &Line) -> bool {
    kind(line.first_word()).is_some() || is_file(line) || is_box(line)
}

/// `0,0,360,200 { ... }` can only be a new frame, because a change has nothing inside.
fn is_box(line: &Line) -> bool {
    let has_place = numbers(line.first_word()).is_some_and(|all| all.len() == 4);
    has_place && (line.has_braces || !line.inside.is_empty())
}

/// These need a finished parent, so they come after it, at their place among its children.
fn comes_later(word: &str) -> bool {
    matches!(word, "chart" | "svg" | "image" | "on")
}

/// What remains to be done for a new layer once it has an ID.
struct Planned<'a> {
    /// The place of its line.
    order: usize,
    keys: Vec<String>,
    words: Words,
    /// The lines inside that come later, and their place among the children.
    later: Vec<(&'a Line, usize)>,
}

struct PlannedFile<'a> {
    /// Where the script names it.
    line: Place,
    keys: Vec<String>,
    parent: Option<usize>,
    index: usize,
    point: Point,
    name: String,
    /// The key in `Files`.
    source: String,
    /// Properties other than `x` and `y` (size, opacity, radius, bindings, etc.).
    words: Words,
    /// Interactions indented below the file.
    later: Vec<&'a Line>,
}

#[derive(Default)]
struct Plan<'a> {
    layers: Vec<Planned<'a>>,
    files: Vec<PlannedFile<'a>>,
    /// Words that were left out.
    faults: Vec<Fault>,
}

/// What new layers find around them.
#[derive(Clone, Copy)]
struct Around {
    has_layout: bool,
    /// Its width and height, if they do not depend on what is inside.
    size: [Option<f64>; 2],
}

impl Script<'_, '_> {
    /// The same as `create`, but `frame 0,0 in=12` names the layer around it.
    pub fn create_placed(&mut self, lines: &[Line]) -> Read<()> {
        let mut open = 0;
        for (at, line) in lines.iter().enumerate() {
            let (head, _) = cut(&line.text);
            let mut all = words(head)?;
            let Some(place) = all.iter().position(|word| word.starts_with("in=")) else {
                continue;
            };
            if open < at {
                self.create(&lines[open..at], None, None)?;
            }
            open = at + 1;
            let parent = all.remove(place);
            let parent = self.context().id(&parent["in=".len()..]);
            let parent = parent.map_err(|fault| fault.at(line))?;
            let mut line = line.clone();
            line.text = all.join(" ") + &line.text[head.len()..];
            self.create(&[line], Some(&parent), None)?;
        }
        match open < lines.len() {
            true => self.create(&lines[open..], None, None),
            false => Ok(()),
        }
    }

    /// Creates the layers of these lines as one step.
    pub fn create(
        &mut self,
        lines: &[Line],
        parent: Option<&str>,
        index: Option<usize>,
    ) -> Read<()> {
        let mut plan = Plan::default();
        let mut later = vec![];
        let holder = match parent {
            Some(parent) => parent.to_owned(),
            None => ids::page(self.design.editor.page()),
        };
        let around = self.around(find(self.design, &holder).ok());
        let layers = self.siblings(lines, None, around, &mut plan, &mut later)?;
        self.state.faults.append(&mut plan.faults);
        let first = match index {
            Some(index) => index,
            None => {
                let holder = find_holder(self.design, Some(&holder))?;
                index_in(self.design, holder, None)?
            }
        };
        if !layers.is_empty() || !plan.files.is_empty() {
            self.insert(&layers, plan, &holder, first)?;
        }
        for (line, place) in later {
            self.later(line, &holder, first + place)
                .map_err(|fault| fault.at(line))?;
        }
        Ok(())
    }

    fn insert(
        &mut self,
        layers: &[NewLayer],
        mut plan: Plan<'_>,
        parent: &str,
        index: usize,
    ) -> Read<()> {
        let mut places = vec![];
        for file in &mut plan.files {
            let import = self.files.get(&file.source).map_err(|text| Fault {
                line: Some(file.line),
                text,
            })?;
            let size = file_size(import, &mut file.words).map_err(|text| Fault {
                line: Some(file.line),
                text,
            })?;
            places.push(scene::Place {
                parent: file.parent,
                index: file.index,
                point: file.point,
                size,
                name: file.name.clone(),
                import,
            });
        }
        let new = scene::insert(self.design, Some(parent), Some(index), layers, places)?;
        let layer_ids: Vec<_> = new.native.iter().map(|id| ids::layer(*id)).collect();
        if layer_ids.len() != plan.layers.len() {
            return Err("the new layers do not fit the script".into());
        }
        let mut file_roots = vec![];
        for (file, ids) in plan.files.iter().zip(&new.files) {
            let ids: Vec<_> = ids.iter().map(|id| ids::layer(*id)).collect();
            for key in &file.keys {
                self.state.keys.ids.insert(key.clone(), ids[0].clone());
            }
            self.state.places.insert(file.line.order, ids[0].clone());
            self.state.touched.push(ids[0].clone());
            file_roots.push(ids[0].clone());
            self.state.contents.extend(ids);
        }
        self.note_missing(new.missing.iter().map(|text| (*text).to_owned()).collect());
        for (new, id) in plan.layers.iter().zip(&layer_ids) {
            for key in &new.keys {
                self.state.keys.ids.insert(key.clone(), id.clone());
            }
            self.state.places.insert(new.order, id.clone());
            self.state.touched.push(id.clone());
            self.state.made.push(id.clone());
        }
        let ids = layer_ids.iter().zip(&plan.layers);
        self.follow(ids.clone().map(|(id, new)| (id.as_str(), &new.words)))?;
        self.warn_about_fonts(&layer_ids);
        for (file, id) in plan.files.into_iter().zip(file_roots) {
            if !file.words.is_empty() {
                self.apply(vec![(id.clone(), file.words)])
                    .map_err(|mut fault| {
                        fault.line.get_or_insert(file.line);
                        fault
                    })?;
            }
            for line in file.later {
                self.later(line, &id, 0).map_err(|fault| fault.at(line))?;
            }
        }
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

    fn has_layout(&self, id: NodeId) -> bool {
        let node = self.design.editor.document().node(id);
        node.is_some_and(|node| node.layout.is_some())
    }

    fn around(&self, id: Option<NodeId>) -> Around {
        let node = id.and_then(|id| self.design.editor.document().node(id));
        // A group is as large as its layers.
        let frame = node.filter(|node| !node.kind.is_group());
        let size = frame.map(|node| [node.size.width, node.size.height]);
        Around {
            has_layout: node.is_some_and(|node| node.layout.is_some()),
            size: size.map_or([None; 2], |size| size.map(Some)),
        }
    }

    /// Reads lines that become the children of one layer, or of `parent` in `create`.
    fn siblings<'a>(
        &self,
        lines: &'a [Line],
        parent: Option<usize>,
        around: Around,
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
            if is_file(line) {
                let file = self.file(line, parent, around, count, plan);
                plan.files.push(file.map_err(|fault| fault.at(line))?);
            } else {
                let layer = self.layer(line, around, plan);
                layers.push(layer.map_err(|fault| fault.at(line))?);
            }
            count += 1;
        }
        Ok(layers)
    }

    fn file<'a>(
        &self,
        line: &'a Line,
        parent: Option<usize>,
        around: Around,
        index: usize,
        plan: &mut Plan<'a>,
    ) -> Read<PlannedFile<'a>> {
        let is_interaction = |line: &&Line| line.first_word() == "on";
        if let Some(inside) = line.inside.iter().find(|line| !is_interaction(line)) {
            return Err(Fault::from("a file cannot contain layers").at(inside));
        }
        let (file, name) = file_parts(line)?;
        let (mut words, keys) = without_keys(words(cut(&line.text).0)?);
        if line.first_word() == "file" {
            words.remove(0);
        }
        if let Some(pos) = words.iter().position(|word| plain(word) == file) {
            words.remove(pos);
        }
        let (mut read, mut faults) = self.context().read_some(&words);
        faults.extend(read.drop_values());
        let is_absolute = read.props.get("absolute") == Some(&true.into());
        if !around.has_layout || is_absolute {
            faults.extend(read.fill_frame(around.size, [0.0; 2]));
        }
        let at = [read.props.remove("x"), read.props.remove("y")]
            .map(|value| value.and_then(|value| value.as_f64()).unwrap_or_default());
        let faults = faults.into_iter().map(|text| Fault::from(text).at(line));
        plan.faults.extend(faults);
        Ok(PlannedFile {
            line: line.place(),
            keys,
            parent,
            index,
            point: Point::new(at[0], at[1]),
            source: key(&name, &file),
            name,
            words: read,
            later: line.inside.iter().filter(is_interaction).collect(),
        })
    }

    /// What the layer of a line without a kind is. `read` is what its words say.
    fn guess(&self, line: &Line, words: &[String], read: &Words) -> Read<&'static str> {
        const TEXTS: [&str; 16] = [
            "text",
            "text_style",
            "font",
            "font_size",
            "font_weight",
            "line_height",
            "text_align",
            "letter_spacing",
            "italic",
            "underline",
            "strikethrough",
            "tabular_numbers",
            "text_case",
            "max_lines",
            "list",
            "paragraph_spacing",
        ];
        // A wrong command would silently become a text, unless it has the look of one.
        let has_size = read.props.contains_key("font_size") && line.text.contains(" : ");
        if let Some(first) = words.first().filter(|_| !line.has_braces && !has_size)
            && first.bytes().all(|b| b.is_ascii_alphabetic())
            && self.context().read(std::slice::from_ref(first)).is_err()
        {
            return Err(format!("there is no command or kind \"{}\"", start(first)).into());
        }
        let has = |names: &[&str]| names.iter().any(|name| read.props.contains_key(*name));
        let has_layers = line.inside.iter().any(|line| line.first_word() != "on");
        Ok(
            if has_layers || line.has_braces || has(&["layout", "padding", "gap", "spread", "wrap"])
            {
                "frame"
            } else if has(&TEXTS) {
                "text"
            } else if has(&["width", "height", "width_mode", "height_mode"]) {
                "rectangle"
            } else {
                "text"
            },
        )
    }

    fn layer<'a>(&self, line: &'a Line, around: Around, plan: &mut Plan<'a>) -> Read<NewLayer> {
        let (head, text) = cut(&line.text);
        let mut words = words(head)?;
        // `16,56 frame 328,32` has the kind behind the place.
        if let [first, second, ..] = &words[..]
            && first.starts_with(|c: char| c.is_ascii_digit())
            && kind(second).is_some()
            && !self.styles.contains_key(second)
        {
            words.swap(0, 1);
        }
        let word = words.first().cloned().unwrap_or_default();
        let named = kind(&word).map(str::to_owned);
        if named.is_some() {
            words.remove(0);
        }
        let is_instance = named.as_deref() == Some("instance");
        let component = match is_instance {
            true if words.is_empty() => return Err("use: instance COMPONENT x,y : name".into()),
            true => Some(self.context().id(&words.remove(0))?),
            false => None,
        };
        let (words, keys) = without_keys(words);
        let (mut own, mut faults) = self.context().read_some(&words);
        let kind = match &named {
            Some(kind) => kind.as_str(),
            None => self.guess(line, &words, &own)?,
        };
        if word == "circle"
            && let Some(width) = own.props.get("width").cloned()
        {
            own.props.entry("height").or_insert(width);
        }
        let mut read = Words::default();
        if kind == "text"
            && let Some(all_texts) = self.styles.get("text")
        {
            read.add(all_texts.clone());
        }
        read.add(own);
        if !is_instance {
            faults.extend(read.drop_values());
        }
        let is_absolute = read.props.get("absolute") == Some(&true.into());
        if !around.has_layout || is_absolute {
            faults.extend(read.fill_frame(around.size, [0.0; 2]));
        }
        read.complete(
            kind == "text",
            kind == "frame",
            is_instance || read.has_layout(),
            &[],
        );
        if let Some(text) = text {
            let name = if kind == "text" { "text" } else { "name" };
            read.props.insert(name.to_owned(), text.into());
        } else if kind == "text" && !read.props.contains_key("text") {
            // One of the wrong words can be the text.
            let mut text = "a text needs \" : content\"".to_owned();
            faults
                .iter()
                .for_each(|fault| text += &format!("; {fault}"));
            return Err(text.into());
        }
        let inside = Around {
            has_layout: read.has_layout(),
            size: ["width", "height"].map(|side| read.number(side).filter(|_| kind != "group")),
        };
        let faults = faults.into_iter();
        let faults = faults.map(|text| Fault::from(text).at(line));
        plan.faults.extend(faults);
        let mut new = json!({ "kind": kind, "props": read.props });
        if let Some(component) = component {
            new["component"] = component.into();
            new["values"] = Value::Object(std::mem::take(&mut read.values));
            new["inside"] = self.inside_instance(&line.inside)?.into();
        }
        let mut layer: NewLayer = request(new)?;
        let number = plan.layers.len();
        plan.layers.push(Planned {
            order: line.order,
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
            let text = format!(
                "a {} cannot contain layers",
                kind.replace("rectangle", "rect")
            );
            return Err(Fault::from(text).at(inside));
        }
        let mut later = vec![];
        let files = plan.files.len();
        layer.children = self.siblings(&line.inside, Some(number), inside, plan, &mut later)?;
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
                let id = self.context().id(&words.remove(0))?;
                let mut read = self.context().read(&words)?;
                read.check_no_values()?;
                read.complete(false, false, true, &[]);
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
        let mut faults = vec![];
        for line in lines {
            let new = self.changes(line, lines, &mut faults);
            all.extend(new.map_err(|fault| fault.at(line))?);
        }
        self.state.faults.extend(faults);
        self.apply(all)
    }

    /// Gives each layer what these words say.
    pub fn apply(&mut self, mut all: Vec<(String, Words)>) -> Read<()> {
        for (id, words) in &mut all {
            let Ok(layer) = find(self.design, id) else {
                continue;
            };
            let node = self.design.editor.document().node(layer);
            let is_text = node.is_some_and(|node| matches!(node.kind, NodeKind::Text(_)));
            let is_frame = node.is_some_and(|node| matches!(node.kind, NodeKind::Frame { .. }));
            let shown = look::shown(self.design, layer);
            let effects = shown["effects"].as_array().map_or(&[][..], |all| all);
            words.complete(is_text, is_frame, self.has_layout(layer), effects);
        }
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

    /// `lines` are all that change something in this step.
    fn changes(
        &self,
        line: &Line,
        lines: &[Line],
        faults: &mut Vec<Fault>,
    ) -> Read<Vec<(String, Words)>> {
        let (head, text) = cut(&line.text);
        let mut words = words(head)?;
        let ids = self.context().ids(&words.remove(0))?;
        // A line from `tree` also says the kind, and the component of an instance.
        if words.first().is_some_and(|word| is_shown_kind(word)) {
            let kind = words.remove(0);
            let is_id = |word: &String| word.bytes().all(|b| b.is_ascii_digit());
            if kind == "instance" && words.first().is_some_and(is_id) {
                words.remove(0);
            }
        }
        if let Some(inside) = line.inside.first() {
            let text = "to add layers inside, use \"in ID\" with them below";
            return Err(Fault::from(text).at(inside));
        }
        let (read, mut wrong) = self.context().read_some(&words);
        if read.is_empty() && text.is_none() {
            return Err(match wrong.is_empty() {
                true => "nothing to change".into(),
                false => wrong.join("; ").into(),
            });
        }
        let document = self.design.editor.document();
        // Another line can give the layer around it a layout.
        let sets_layout = |line: &Line| {
            let words = [
                "layout", "row", "column", "grid", "center", "padding", "pad", "gap", "spread",
                "wrap",
            ];
            words.iter().any(|word| line.text.contains(word))
        };
        let sets_layout = lines.iter().any(sets_layout);
        let mut all = vec![];
        for id in ids {
            let layer = find(self.design, &id)?;
            let mut words = read.clone();
            if let Some(text) = &text {
                words.props.extend([self.content(&id, text)?]);
            }
            if document.instance(layer).is_none() {
                wrong.extend(words.drop_values());
            }
            let node = document.node(layer);
            let around = self.around(node.and_then(|node| node.parent.node()));
            if !sets_layout && !around.has_layout {
                let place = node.map(|node| node.transform.position).unwrap_or_default();
                let place = [place.x, place.y];
                wrong.extend(words.fill_frame(around.size, place));
            }
            if words.is_empty() {
                return Err(wrong.join("; ").into());
            }
            all.push((id, words));
        }
        wrong.sort();
        wrong.dedup();
        faults.extend(wrong.into_iter().map(|text| Fault::from(text).at(line)));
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

/// Computes the target size of an imported raster image, keeping aspect ratio when only one side
/// is given (matching `image`). Static dimensions are removed from `words` so they apply before
/// layout settling.
fn file_size(import: &Import, words: &mut Words) -> Result<Option<Size>, String> {
    let mut nodes = import.document.nodes();
    let Some((_, node)) = nodes.next() else {
        return Ok(None);
    };
    if nodes.next().is_some() || !matches!(node.kind, NodeKind::Rectangle) {
        return Ok(None);
    }
    let width = words.number("width");
    let height = words.number("height");
    if width.is_none() && height.is_none() {
        return Ok(None);
    }
    let own = node.size;
    let has_w_other =
        words.props.contains_key("width_mode") || words.bindings.contains_key("width");
    let has_h_other =
        words.props.contains_key("height_mode") || words.bindings.contains_key("height");
    let size = match (width, height) {
        (Some(w), Some(h)) => Size::new(w, h),
        (Some(w), None) if !has_h_other && own.width > 0.0 => {
            Size::new(w, own.height * w / own.width)
        }
        (None, Some(h)) if !has_w_other && own.height > 0.0 => {
            Size::new(own.width * h / own.height, h)
        }
        (Some(w), None) => Size::new(w, own.height),
        (None, Some(h)) => Size::new(own.width, h),
        (None, None) => return Ok(None),
    };
    if size.width <= 0.0 || size.height <= 0.0 {
        return Err("width and height: must be larger than 0".to_owned());
    }
    words.props.remove("width");
    words.props.remove("height");
    Ok(Some(size))
}

/// Takes the `@name` out of the words, without the `@`.
pub(super) fn without_keys(words: Vec<String>) -> (Vec<String>, Vec<String>) {
    let (keys, words): (Vec<_>, Vec<_>) = words.into_iter().partition(|word| is_key(word));
    let keys = keys.iter().map(|key| key[1..].to_owned()).collect();
    (words, keys)
}
