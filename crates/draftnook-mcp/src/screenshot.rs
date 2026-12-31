//! Draws a layer or a page for an agent.

use draftnook_doc::Parent;
use draftnook_doc::kurbo::Rect;
use draftnook_scene::build_layers;
use serde_json::{Value, json};

use crate::props::short;
use crate::queue::Design;
use crate::read::find_parent;

/// In pixels. More would only cost the agent time.
const MAX_SIDE: f64 = 2000.0;
/// How many pixels a picture has if nobody asks for a scale. Agents pay for each part of it, and
/// this is enough to judge a layout.
const PIXELS: f64 = 500_000.0;

/// The same picture as an export, but a page has its background. The second value tells
/// the agent what it sees. `area` is x, y, width and height, in the coordinates of the
/// layers inside.
pub(crate) fn png(
    design: &Design,
    id: Option<&str>,
    area: Option<[f64; 4]>,
    scale: Option<f64>,
) -> Result<(Vec<u8>, Value), String> {
    if scale.is_some_and(|scale| scale.is_nan() || scale <= 0.0) {
        return Err("scale: must be larger than 0".to_owned());
    }
    let document = design.editor.document();
    let parent = find_parent(design, id)?;
    let layers = match parent {
        Parent::Node(id) => vec![id],
        Parent::Page(_) => document.children(parent).unwrap_or_default().to_vec(),
    };
    let mut scene = build_layers(document, &layers, design.editor.fonts());
    if let Parent::Page(id) = parent {
        scene.background = document.page(id).map(|page| page.background);
    }
    let whole = scene.bounds().ok_or("There is nothing to see here.")?;
    let to_page = document.to_page(parent);
    let shown = match area {
        None => whole,
        Some([x, y, width, height]) => {
            let area = Rect::new(x, y, x + width, y + height);
            let is_valid = area.is_finite() && width > 0.0 && height > 0.0;
            let shown = to_page.transform_rect_bbox(area).intersect(whole);
            if !is_valid || shown.width() <= 0.0 || shown.height() <= 0.0 {
                let [x, y, width, height] = numbers(to_page.inverse().transform_rect_bbox(whole));
                return Err(format!(
                    "area: nothing is there. Everything lies in [{x}, {y}, {width}, {height}]."
                ));
            }
            shown
        }
    };
    let scale = scale.unwrap_or_else(|| (PIXELS / shown.area()).sqrt().min(1.0));
    let scale = scale.min(MAX_SIDE / shown.width().max(shown.height()));
    let png = draftnook_export::png_of(&scene, shown, scale).map_err(|error| error.to_string())?;
    let numbers = |area| numbers(to_page.inverse().transform_rect_bbox(area));
    let about = json!({
        "scale": short(scale),
        "area": numbers(shown),
        "whole": numbers(whole),
    });
    Ok((png, about))
}

fn numbers(area: Rect) -> [f64; 4] {
    [area.x0, area.y0, area.width(), area.height()].map(short)
}
