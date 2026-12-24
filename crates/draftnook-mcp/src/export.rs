//! A layer as text for a project of the user. The agent gets it as an answer and writes the
//! file itself, because this server never touches files.

use draftnook_export::{Language, code, svg};
use draftnook_scene::build_layers;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ids;
use crate::queue::Design;
use crate::read::find;

/// More would fill the memory of the agent. Usually, this is a photo inside of the SVG.
const MAX_BYTES: usize = 200_000;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct ExportLayer {
    id: String,
    format: Format,
    /// With false, an SVG has no content of photos and complex gradients. `left_out` is their
    /// number. The default is true.
    pictures: Option<bool>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum Format {
    /// Texts stay texts and need their font.
    Svg,
    /// With the variables of the design.
    Css,
}

pub(crate) fn layer(design: &Design, wanted: &ExportLayer) -> Result<Value, String> {
    let id = find(design, &wanted.id)?;
    let document = design.editor.document();
    let fonts = design.editor.fonts();
    let empty = || "id: there is nothing to see. The layer is hidden or empty.".to_owned();
    let (mut content, about) = match wanted.format {
        Format::Svg => {
            let scene = build_layers(document, &[id], fonts);
            let file = svg(&scene, 1.0, true).map_err(|error| error.to_string())?;
            let notes = (!file.notes.is_empty()).then(|| ("notes", json!(file.notes)));
            let text = String::from_utf8(file.bytes).map_err(|error| error.to_string())?;
            (text, notes)
        }
        Format::Css => {
            let code = code(document, id, fonts, Language::Css).ok_or_else(empty)?;
            let pictures = code.pictures.iter();
            let pictures =
                pictures.map(|(file, id)| json!({ "file": file, "id": ids::layer(*id) }));
            let pictures: Vec<_> = pictures.collect();
            let pictures = (!pictures.is_empty()).then(|| ("pictures", pictures.into()));
            (code.text, pictures)
        }
    };
    let mut left_out = 0;
    if wanted.pictures == Some(false) {
        (content, left_out) = without_pictures(&content);
    }
    if content.len() > MAX_BYTES {
        return Err(format!(
            "id: the result has {} KB, and {} KB is the limit. Export the layers inside of it \
             one by one, or use pictures: false.",
            content.len() / 1000,
            MAX_BYTES / 1000,
        ));
    }
    let mut answer = json!({ "content": content });
    if left_out > 0 {
        answer["left_out"] = left_out.into();
    }
    if let Some((name, value)) = about {
        answer[name] = value;
    }
    Ok(answer)
}

/// Texts cannot contain this, because their quotes are written as `&quot;`.
fn without_pictures(svg: &str) -> (String, usize) {
    let mut parts = svg.split("href=\"data:image/");
    let mut short = parts.next().unwrap_or_default().to_owned();
    let mut count = 0;
    for part in parts {
        let rest = part.split_once('"').map_or("", |(_, rest)| rest);
        short += "href=\"\"";
        short += rest;
        count += 1;
    }
    (short, count)
}
