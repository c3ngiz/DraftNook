//! Layers from the formats of other programs. SVGs arrive as text in the request; pictures can
//! arrive as Base64 in `data` or as a local PNG, JPG or WebP file in `path` (up to 10 MB).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use draftnook_doc::kurbo::{Point, Size};
use draftnook_doc::{NodeId, Op};
use draftnook_import::{Import, ImportError};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commit::{check_count, check_name, commit, find_holder, index_in};
use crate::queue::Design;
use crate::read::outcome;

pub(crate) const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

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
        check_name(&self.name)?;
        if !self.svg.trim_start().starts_with('<') {
            return Err("svg: this is no SVG. It has to start with <svg".to_owned());
        }
        let bytes = self.svg.clone().into_bytes();
        draftnook_import::read(&self.name, bytes).map_err(|error| format!("svg: {error}"))
    }
}

pub(crate) fn svg(design: &mut Design, new: &ImportSvg, import: &Import) -> Result<Value, String> {
    let at = Place {
        parent: new.parent.as_deref(),
        index: new.index,
        position: Point::new(new.x, new.y),
        size: None,
    };
    let layers = insert(design, import, &at, "Imported an SVG")?;
    let mut answer = json!({ "layers": outcome(design, &layers, new.depth.unwrap_or(1)) });
    if !import.unsupported.is_empty() {
        answer["missing"] = import.unsupported.iter().copied().collect();
    }
    Ok(answer)
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct AddImage {
    /// The content of a PNG, JPG or WebP file as Base64, up to 10 MB. Send either `data` or `path`.
    data: Option<String>,
    /// Absolute path to a local PNG, JPG or WebP file, up to 10 MB. Send either `path` or `data`.
    path: Option<String>,
    name: String,
    /// The page or the layer that gets it. Without it, this is the page that is shown.
    parent: Option<String>,
    /// After how many children of `parent` it goes. Without it, it comes last.
    index: Option<usize>,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    /// Without `width` and `height`, one pixel is one unit. With only one of them, the other
    /// one follows. With both, the picture covers the layer and is cut where it is too large.
    width: Option<f64>,
    height: Option<f64>,
}

impl AddImage {
    pub fn read(&self) -> Result<Import, String> {
        check_name(&self.name)?;
        let (field, bytes) = match (&self.data, &self.path) {
            (Some(data), None) => ("data", decode_image_data(data)?),
            (None, Some(path)) => ("path", read_image_file(path)?),
            (Some(_), Some(_)) => {
                return Err("data and path: send either data or path, not both".to_owned());
            }
            (None, None) => {
                return Err("data or path: send Base64 in data or a local file in path".to_owned());
            }
        };
        if bytes.trim_ascii_start().starts_with(b"<") {
            return Err(format!("{field}: use import_svg for an SVG"));
        }
        draftnook_import::read(&self.name, bytes).map_err(|error| match error {
            // The app can say SVG here, because it has one way to import for all files.
            ImportError::Unsupported => {
                format!("{field}: this kind of file is not supported. Use PNG, JPG or WebP.")
            }
            error => format!("{field}: {error}"),
        })
    }
}

fn decode_image_data(raw: &str) -> Result<Vec<u8>, String> {
    let data = match raw.split_once(";base64,") {
        Some((_, data)) => data,
        None => raw,
    };
    STANDARD.decode(data.trim()).map_err(|_| {
        "data: this is no Base64. Send the content of the file or use path.".to_owned()
    })
}

pub(crate) fn read_image_file(raw: &str) -> Result<Vec<u8>, String> {
    let file = Path::new(raw);
    if !file.is_absolute() {
        return Err("path: must be an absolute path to a local file".to_owned());
    }
    let meta = std::fs::metadata(file).map_err(|error| format!("path: {error}"))?;
    if !meta.is_file() {
        return Err("path: must point to a file".to_owned());
    }
    if meta.len() > MAX_IMAGE_BYTES {
        return Err("path: the file is larger than 10 MB".to_owned());
    }
    let mut handle = File::open(file).map_err(|error| format!("path: {error}"))?;
    let mut bytes = Vec::new();
    handle
        .by_ref()
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("path: {error}"))?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("path: the file is larger than 10 MB".to_owned());
    }
    Ok(bytes)
}

pub(crate) fn image(design: &mut Design, new: &AddImage, import: &Import) -> Result<Value, String> {
    let mut nodes = import.document.nodes();
    let (_, picture) = nodes.next().ok_or("data: there is no picture")?;
    let own = picture.size;
    let size = match (new.width, new.height) {
        (None, None) => own,
        (Some(width), None) => Size::new(width, own.height * width / own.width),
        (None, Some(height)) => Size::new(own.width * height / own.height, height),
        (Some(width), Some(height)) => Size::new(width, height),
    };
    if size.width <= 0.0 || size.height <= 0.0 {
        return Err("width and height: must be larger than 0".to_owned());
    }
    let at = Place {
        parent: new.parent.as_deref(),
        index: new.index,
        position: Point::new(new.x, new.y),
        size: Some(size),
    };
    let layers = insert(design, import, &at, "Added an image")?;
    Ok(outcome(design, &layers, 0))
}

struct Place<'a> {
    parent: Option<&'a str>,
    index: Option<usize>,
    position: Point,
    /// Or else its own.
    size: Option<Size>,
}

fn insert(
    design: &mut Design,
    import: &Import,
    at: &Place,
    text: &str,
) -> Result<Vec<NodeId>, String> {
    let parent = find_holder(design, at.parent)?;
    let first = index_in(design, parent, at.index)?;
    check_count(import.document.nodes().count())?;
    let mut ops = vec![];
    let mut layers = vec![];
    let new = design.editor.layers_from(&import.document);
    for (number, mut subtree) in new.into_iter().enumerate() {
        if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
            node.transform.position = at.position;
            node.size = at.size.unwrap_or(node.size);
        }
        layers.push(subtree.root);
        ops.push(Op::Insert {
            subtree,
            parent,
            index: first + number,
        });
    }
    commit(design, ops, text.to_owned(), &layers)?;
    Ok(layers)
}
