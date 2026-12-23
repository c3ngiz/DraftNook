//! Draws a layer or a page for an agent.

use draftnook_doc::Parent;
use draftnook_scene::build_layers;

use crate::queue::Design;
use crate::read::find_parent;

/// In pixels. More would only cost the agent time.
const MAX_SIDE: f64 = 2000.0;

/// The same picture as an export, so agents see what the user sees.
pub(crate) fn png(design: &Design, id: Option<&str>, scale: f64) -> Result<Vec<u8>, String> {
    if scale.is_nan() || scale <= 0.0 {
        return Err("scale: must be larger than 0".to_owned());
    }
    let document = design.editor.document();
    let parent = find_parent(design, id)?;
    let layers = match parent {
        Parent::Node(id) => vec![id],
        Parent::Page(_) => document.children(parent).unwrap_or_default().to_vec(),
    };
    let scene = build_layers(document, &layers, design.editor.fonts());
    let size = scene.bounds().map(|bounds| bounds.size());
    let side = size.map_or(0.0, |size| size.width.max(size.height));
    let scale = scale.min(MAX_SIDE / side);
    draftnook_export::png(&scene, scale).map_err(|error| error.to_string())
}
