//! Layers from the formats of other programs. The content is always a part of the request.
//! With a path or an address, an agent could look at any file of the user.

use draftnook_doc::Op;
use draftnook_doc::kurbo::Point;
use draftnook_import::Import;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::queue::Design;
use crate::read::outcome;
use crate::system::is_name;
use crate::write::{check_count, commit, find_holder, index_in};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct ImportSvg {
    /// The content of the file, from `<svg` to `</svg>`. Its size is that of the new frame.
    svg: String,
    name: String,
    /// The page or the layer that gets it. Without it, this is the page that is shown.
    parent: Option<String>,
    /// After how many children of `parent` it goes. Without it, it comes last.
    index: Option<usize>,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    /// How many levels of the new layers are in the answer. The default is 1.
    depth: Option<u32>,
}

impl ImportSvg {
    /// Can take a while, so it happens before the app has to do anything.
    pub fn read(&self) -> Result<Import, String> {
        if !is_name(&self.name) {
            return Err("name: needs 1 to 200 letters".to_owned());
        }
        if !self.svg.trim_start().starts_with('<') {
            return Err("svg: this is no SVG. It has to start with <svg".to_owned());
        }
        let bytes = self.svg.clone().into_bytes();
        draftnook_import::read(&self.name, bytes).map_err(|error| format!("svg: {error}"))
    }
}

pub(crate) fn svg(design: &mut Design, new: &ImportSvg, import: &Import) -> Result<Value, String> {
    let parent = find_holder(design, new.parent.as_deref())?;
    let index = index_in(design, parent, new.index)?;
    check_count(import.document.nodes().count())?;
    let mut ops = vec![];
    let mut layers = vec![];
    for (number, mut subtree) in design
        .editor
        .layers_from(&import.document)
        .into_iter()
        .enumerate()
    {
        if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
            node.transform.position = Point::new(new.x, new.y);
        }
        layers.push(subtree.root);
        ops.push(Op::Insert {
            subtree,
            parent,
            index: index + number,
        });
    }
    commit(design, ops, "Imported an SVG".to_owned(), &layers)?;
    let mut answer = json!({ "layers": outcome(design, &layers, new.depth.unwrap_or(1)) });
    if !import.unsupported.is_empty() {
        answer["missing"] = import.unsupported.iter().copied().collect();
    }
    Ok(answer)
}
