//! Compact screen requests. Expand data, never code. Use the same properties, layout
//! and undo path as create_layers. File I/O and decoding happen off the editor thread.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use draftnook_doc::kurbo::{Point, Size};
use draftnook_doc::{NodeId, Op, Parent};
use draftnook_import::Import;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::commit::{
    check_count, check_locks, check_name, commit, find_holder, index_in, layers_text,
};
use crate::imports::{MAX_IMAGE_BYTES, read_image_file};
use crate::queue::Design;
use crate::{ids, read, write};

type Properties = Map<String, Value>;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateScene {
    /// Target page ID (p...) or frame/group/section ID. Defaults to the current page.
    parent: Option<String>,
    /// Absolute directory for asset filenames (PNG/JPG/WebP/SVG, no subdirectories, max 10 MB total).
    dir: Option<PathBuf>,
    /// Local aliases mapping name to [kind, default props]. Shallow-merged; layer props override
    /// defaults; cannot alias "asset" or chain aliases.
    #[serde(default)]
    styles: BTreeMap<String, (String, Properties)>,
    /// Root layers (1..=1000 total layers after expansion, max depth 32).
    layers: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Repeat {
    each: Value,
    rows: Vec<Vec<Value>>,
}

struct Placement {
    parent: usize,
    index: usize,
    point: Point,
    name: String,
    file: String,
}

#[derive(Default)]
struct Assets {
    files: BTreeMap<String, Import>,
    places: Vec<Placement>,
    bytes: u64,
    layers: usize,
}

pub(crate) struct Scene {
    parent: Option<String>,
    layers: Vec<write::NewLayer>,
    assets: Assets,
}

struct Reader {
    styles: BTreeMap<String, (String, Properties)>,
    directory: Option<PathBuf>,
    assets: Assets,
    native: usize,
    remaining: usize,
    depth: usize,
}

impl CreateScene {
    pub fn prepare(self) -> Result<Scene, String> {
        let mut reader = Reader {
            styles: self.styles,
            directory: self.dir,
            assets: Assets::default(),
            native: 0,
            // Bound amplification from repeated templates and large common styles.
            remaining: 10 * 1024 * 1024,
            depth: 0,
        };
        let layers = reader.siblings(&self.layers, None, false, "layers")?;
        Ok(Scene {
            parent: self.parent,
            layers,
            assets: reader.assets,
        })
    }
}

fn charge(remaining: &mut usize, bytes: usize) -> Result<(), String> {
    *remaining = remaining
        .checked_sub(bytes)
        .ok_or("Expanded rows and styles exceed 10 MB.")?;
    Ok(())
}

// Only array slots are positional. Map order is not reliable across clients.
fn count_slots(parts: &Value) -> usize {
    match parts.as_array() {
        Some(items) => items
            .iter()
            .map(|item| if item.is_null() { 1 } else { count_slots(item) })
            .sum(),
        None => 0,
    }
}

fn fill(
    parts: &mut Value,
    row: &mut impl Iterator<Item = Value>,
    row_index: usize,
    col_index: &mut usize,
) -> Result<(), String> {
    if let Some(items) = parts.as_array_mut() {
        for item in items {
            if item.is_null() {
                let value = row
                    .next()
                    .ok_or_else(|| format!("row {row_index}: too few values"))?;
                if !matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_)) {
                    return Err(format!(
                        "row {row_index}, value {}: use strings, numbers or booleans",
                        *col_index
                    ));
                }
                *col_index += 1;
                *item = value;
            } else {
                fill(item, row, row_index, col_index)?;
            }
        }
    }
    Ok(())
}

impl Reader {
    fn siblings(
        &mut self,
        items: &[Value],
        parent: Option<usize>,
        repeated: bool,
        path: &str,
    ) -> Result<Vec<write::NewLayer>, String> {
        if self.depth >= 32 {
            return Err("layers: use at most 32 levels per scene".into());
        }
        self.depth += 1;
        let mut layers = vec![];
        let mut index = 0;
        for (slot, item) in items.iter().enumerate() {
            let item_path = format!("{path}[{slot}]");
            if item.is_object() {
                if repeated {
                    return Err(format!("{item_path}: nested repeats are not supported"));
                }
                let Repeat { each, rows } =
                    Repeat::deserialize(item).map_err(|error| format!("{item_path}: {error}"))?;
                check_count(rows.len())?;
                charge(
                    &mut self.remaining,
                    each.to_string().len().saturating_mul(rows.len()),
                )?;
                let expected = count_slots(&each);
                for (row_index, row) in rows.into_iter().enumerate() {
                    if row.len() != expected {
                        return Err(format!(
                            "{item_path} row {row_index}: expected {expected} values for null slots, got {}",
                            row.len()
                        ));
                    }
                    let mut layer = each.clone();
                    let mut values = row.into_iter();
                    let mut col_index = 0;
                    fill(&mut layer, &mut values, row_index, &mut col_index)
                        .map_err(|error| format!("{item_path} {error}"))?;
                    let row_path = format!("{item_path}.rows[{row_index}]");
                    if let Some(value) = self.layer(&layer, parent, index, true, &row_path)? {
                        layers.push(value);
                    }
                    index += 1;
                }
            } else {
                if let Some(value) = self.layer(item, parent, index, repeated, &item_path)? {
                    layers.push(value);
                }
                index += 1;
            }
        }
        self.depth -= 1;
        Ok(layers)
    }

    fn layer(
        &mut self,
        item: &Value,
        parent: Option<usize>,
        index: usize,
        repeated: bool,
        path: &str,
    ) -> Result<Option<write::NewLayer>, String> {
        const EXPECTED: &str = "Expected [kind,name or text,x,y,width?,height?,props?,children?].";
        let expected = || format!("at {path}: {EXPECTED}");
        let parts = item.as_array().ok_or_else(expected)?;
        let [Value::String(alias), Value::String(name), x, y, tail @ ..] = parts.as_slice() else {
            return Err(expected());
        };
        let mut tail = tail;
        let point = Point::new(
            x.as_f64().ok_or_else(expected)?,
            y.as_f64().ok_or_else(expected)?,
        );
        if alias == "asset" {
            let [Value::String(file)] = tail else {
                return Err(format!(
                    "at {path}: asset expects [\"asset\",name,x,y,filename]"
                ));
            };
            let parent =
                parent.ok_or_else(|| format!("at {path}: asset must be inside a frame"))?;
            self.assets.push(
                self.directory.as_deref(),
                Placement {
                    parent,
                    index,
                    point,
                    name: name.clone(),
                    file: file.clone(),
                },
            )?;
            check_count(self.native + self.assets.layers)?;
            return Ok(None);
        }
        let number = self.native;
        self.native += 1;
        check_count(self.native + self.assets.layers)?;
        let (kind, mut props) = if let Some((kind, defaults)) = self.styles.get(alias) {
            charge(
                &mut self.remaining,
                serde_json::to_vec(defaults)
                    .map_err(|e| e.to_string())?
                    .len(),
            )?;
            (kind.as_str(), defaults.clone())
        } else {
            (alias.as_str(), Map::new())
        };
        if let [w, rest @ ..] = tail
            && w.is_number()
        {
            let [h, rest @ ..] = rest else {
                return Err(format!(
                    "layer {} ({path}): give width and height together",
                    read::start(name)
                ));
            };
            if !h.is_number() {
                return Err(format!(
                    "layer {} ({path}): give width and height together",
                    read::start(name)
                ));
            }
            props.insert("width".into(), w.clone());
            props.insert("height".into(), h.clone());
            tail = rest;
        }
        if let [Value::Object(extra), rest @ ..] = tail {
            props.extend(extra.clone());
            tail = rest;
        }
        if kind == "text" && props.contains_key("text") {
            return Err(format!(
                "layer {} ({path}): put text content in slot 1, not props.text (use props.name for a custom layer name)",
                read::start(name)
            ));
        }
        let key = if kind == "text" { "text" } else { "name" };
        props.insert(key.into(), name.clone().into());
        props.insert("x".into(), x.clone());
        props.insert("y".into(), y.clone());
        let mut value = json!({"kind":kind});
        value["props"] = Value::Object(props);
        let mut layer: write::NewLayer = serde_json::from_value(value).map_err(|e| {
            let detail: String = e.to_string().chars().take(800).collect();
            format!("layer {} ({path}): {detail}", read::start(name))
        })?;
        match tail {
            [] => (),
            [Value::Array(items)] if matches!(kind, "frame" | "section" | "group") => {
                let before = self.assets.places.len();
                let child_path = format!("{path}.children");
                layer.children = self.siblings(items, Some(number), repeated, &child_path)?;
                layer.has_assets = before != self.assets.places.len();
            }
            [Value::Array(_)] => {
                return Err(format!(
                    "layer {} ({path}): only frame, section and group can have children",
                    read::start(name)
                ));
            }
            _ => return Err(expected()),
        }
        Ok(Some(layer))
    }
}

impl Assets {
    fn push(&mut self, directory: Option<&Path>, place: Placement) -> Result<(), String> {
        check_name(&place.name)?;
        if !self.files.contains_key(&place.file) {
            let import = read_asset(directory, &place.file, &place.name, &mut self.bytes)?;
            self.files.insert(place.file.clone(), import);
        }
        self.layers += self.files[&place.file].document.nodes().count();
        self.places.push(place);
        Ok(())
    }
}

/// Reads a file that lies directly in the folder. `bytes` is the size of all files until now.
pub(crate) fn read_asset(
    directory: Option<&Path>,
    file: &str,
    name: &str,
    bytes: &mut u64,
) -> Result<Import, String> {
    let dir = directory
        .filter(|p| p.is_absolute())
        .ok_or("dir: expected an absolute asset directory")?;
    let mut parts = Path::new(file).components();
    if !matches!(parts.next(), Some(Component::Normal(_))) || parts.next().is_some() {
        return Err("asset: use a filename within dir".into());
    }
    let dir = dir.canonicalize().map_err(|e| format!("dir: {e}"))?;
    let path = dir
        .join(file)
        .canonicalize()
        .map_err(|e| format!("asset: {e}"))?;
    if !path.starts_with(&dir) {
        return Err("asset: file lies outside dir".into());
    }
    let content = read_image_file(path.to_str().ok_or("asset: invalid path")?)?;
    *bytes += content.len() as u64;
    if *bytes > MAX_IMAGE_BYTES {
        return Err("assets: more than 10 MB in total".into());
    }
    draftnook_import::read(name, content).map_err(|e| format!("asset: {e}"))
}

impl Scene {
    pub fn insert(self, design: &mut Design) -> Result<Value, String> {
        let places = self.assets.places.into_iter().map(|place| Place {
            parent: Some(place.parent),
            index: place.index,
            point: place.point,
            size: None,
            import: &self.assets.files[&place.file],
            name: place.name,
        });
        let places = places.collect();
        let new = insert(design, self.parent.as_deref(), None, &self.layers, places)?;
        let mut result = read::outcome_ids(design, &new.roots, u32::MAX);
        result["ids"] = new.roots.into_iter().map(ids::layer).collect();
        if !new.missing.is_empty() {
            result["missing"] = new.missing.into_iter().collect();
        }
        Ok(result)
    }
}

/// Where a file goes.
pub(crate) struct Place<'a> {
    /// Which of the new layers holds it, counted from the first one down through its children.
    /// Without it, it goes next to the new layers.
    pub parent: Option<usize>,
    pub index: usize,
    pub point: Point,
    /// Or else its own.
    pub size: Option<Size>,
    pub name: String,
    pub import: &'a Import,
}

pub(crate) struct Inserted {
    pub roots: Vec<NodeId>,
    /// All new layers from `layers`, in the order in which `Place::parent` counts them.
    pub native: Vec<NodeId>,
    /// For each file its layers. The first one contains the others.
    pub files: Vec<Vec<NodeId>>,
    /// What DraftNook does not know in the files.
    pub missing: BTreeSet<&'static str>,
}

/// Creates layers together with files between them, as one undo step.
pub(crate) fn insert(
    design: &mut Design,
    parent: Option<&str>,
    index: Option<usize>,
    layers: &[write::NewLayer],
    places: Vec<Place>,
) -> Result<Inserted, String> {
    let (mut ops, roots) = match layers.is_empty() && !places.is_empty() {
        true => (vec![], vec![]),
        false => write::prepare(design, parent, index, layers)?,
    };
    let holder = find_holder(design, parent)?;
    let first = index_in(design, holder, index)?;
    check_locks(design.editor.document(), holder.node())?;
    // Index native parents in the same preorder as Reader. Imported vector children
    // must never change these indices, even when placed behind the first native child.
    let mut native: Vec<NodeId> = vec![];
    for op in &ops {
        if let Op::Insert { subtree, .. } = op {
            let mut stack = vec![subtree.root];
            while let Some(id) = stack.pop() {
                native.push(id);
                stack.extend(subtree.nodes[&id].children.iter().rev().copied());
            }
        }
    }
    let mut missing = BTreeSet::new();
    let mut files = vec![];
    let mut shown = roots.clone();
    for place in places {
        let is_next_to = place.parent.is_none();
        let (parent, index) = match place.parent {
            Some(parent) => {
                let parent = *native.get(parent).ok_or("asset: missing parent")?;
                (Parent::Node(parent), place.index)
            }
            None => (holder, first + place.index),
        };
        missing.extend(place.import.unsupported.iter().copied());
        let mut trees = design.editor.layers_from(&place.import.document);
        let mut subtree = trees
            .pop()
            .filter(|_| trees.is_empty())
            .ok_or("asset: expected one picture or SVG")?;
        let root = subtree.root;
        let node = subtree.nodes.get_mut(&root).ok_or("asset: missing root")?;
        node.name = place.name;
        node.transform.position = place.point;
        if let Some(size) = place.size {
            node.size = size;
        }
        shown.extend(is_next_to.then_some(root));
        let inside = subtree.nodes.keys().filter(|id| **id != root);
        files.push([root].into_iter().chain(inside.copied()).collect());
        ops.push(Op::Insert {
            subtree,
            parent,
            index,
        });
    }
    let count = native.len() + files.iter().map(Vec::len).sum::<usize>();
    check_count(count)?;
    write::settle_sizes(design, &mut ops)?;
    let text = format!("Created {}", layers_text(count));
    commit(design, ops, text, &shown)?;
    Ok(Inserted {
        roots,
        native,
        files,
        missing,
    })
}
