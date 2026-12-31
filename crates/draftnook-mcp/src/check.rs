//! Looks for typical mistakes in a design.

use std::collections::BTreeMap;

use draftnook_doc::kurbo::{Affine, Rect};
use draftnook_doc::{
    Action, NodeId, NodeKind, PageId, Parent, StyleKind, TextSizing, VariableKind,
};
use draftnook_render::{needed_contrast, text_contrasts};
use draftnook_scene::build_layers;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ids;
use crate::queue::Design;
use crate::read::{find_parent, paged};

/// The window stands still meanwhile. This many take about half a second.
const MAX_LAYERS: usize = 2000;
/// How many layers are named for one color.
const EXAMPLES: usize = 10;
/// Rounding and soft edges are no mistake.
const TOLERANCE: f64 = 1.0;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CheckDesign {
    /// A layer or a page. Without it, this is the page that is shown.
    id: Option<String>,
    /// Leaves out this many problems, if there are too many for one answer.
    #[serde(default)]
    skip: usize,
    /// Lists the colors without a variable. On /mcp/agent, the default is to count them.
    pub colors: Option<bool>,
}

pub(crate) fn check(
    design: &Design,
    wanted: &CheckDesign,
    lists_colors: bool,
) -> Result<Value, String> {
    let document = design.editor.document();
    let parent = find_parent(design, wanted.id.as_deref())?;
    let (layers, page) = match parent {
        Parent::Page(page) => (
            document.children(parent).unwrap_or_default().to_vec(),
            Some(page),
        ),
        Parent::Node(id) => (vec![id], document.page_of(id)),
    };
    let count = document.with_all_descendants(&layers).len();
    if count > MAX_LAYERS {
        return Err(format!(
            "id: {count} layers are too many. The limit is {MAX_LAYERS}. Check one screen after \
             the other."
        ));
    }
    let mut checker = Checker {
        design,
        page,
        problems: weak_texts(design, &layers, page),
        colors: BTreeMap::new(),
    };
    for id in layers {
        checker.layer(id, &[]);
    }
    let mut problems = checker.problems;
    // Without color variables, nobody has decided to use them.
    let mut variables = document.collections().iter().flat_map(|all| &all.variables);
    let uses_variables = variables.any(|variable| variable.kind == VariableKind::Color);
    if uses_variables && lists_colors {
        problems.extend(checker.colors.into_iter().map(|(color, layers)| {
            let examples = layers.iter().take(EXAMPLES).map(|id| ids::layer(*id));
            json!({
                "problem": "color_without_variable",
                "color": color,
                "count": layers.len(),
                "layers": examples.collect::<Vec<_>>(),
            })
        }));
    } else if uses_variables && !checker.colors.is_empty() {
        let count = checker.colors.len();
        problems.push(json!({ "problem": "color_without_variable", "colors": count }));
    }
    Ok(paged(problems, wanted.skip))
}

/// Texts that are hard to read, the worst ones first.
fn weak_texts(design: &Design, layers: &[NodeId], page: Option<PageId>) -> Vec<Value> {
    let document = design.editor.document();
    let mut scene = build_layers(document, layers, design.editor.fonts());
    scene.background = page
        .and_then(|page| document.page(page))
        .map(|page| page.background);
    let mut found = text_contrasts(&scene);
    found.sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
    let weak = found.iter().filter_map(|found| {
        let node = document.node(found.node)?;
        let NodeKind::Text(content) = &node.kind else {
            return None;
        };
        let needed = needed_contrast(content.size, content.weight);
        (found.ratio < needed).then(|| {
            json!({
                "problem": "low_contrast",
                "id": ids::layer(found.node),
                "name": node.name,
                "contrast": format!("{:.1}", found.ratio),
                "needed": format!("{needed:.1}"),
            })
        })
    });
    weak.collect()
}

struct Checker<'a> {
    design: &'a Design<'a>,
    page: Option<PageId>,
    problems: Vec<Value>,
    colors: BTreeMap<String, Vec<NodeId>>,
}

/// A frame that hides what sticks out of it. In a direction in which it scrolls, everything
/// can be reached.
#[derive(Clone, Copy)]
struct Clip {
    frame: NodeId,
    /// From the page to the frame.
    to_frame: Affine,
    area: Rect,
}

impl Checker<'_> {
    fn layer(&mut self, id: NodeId, clips: &[Clip]) {
        let document = self.design.editor.document();
        let Some(node) = document.node(id).filter(|node| node.visible) else {
            return;
        };
        let mut problem = |kind: &str, about: Value| {
            let mut problem = json!({
                "problem": kind,
                "id": ids::layer(id),
                "name": node.name,
            });
            if let (Some(all), Value::Object(about)) = (problem.as_object_mut(), about) {
                all.extend(about);
            }
            self.problems.push(problem);
        };
        let to_page = document.to_page(Parent::Node(id));
        if let NodeKind::Text(content) = &node.kind {
            let layout = self.design.editor.fonts().layout(content, node.size);
            let hidden_by = clips.iter().find(|clip| {
                let shown = (clip.to_frame * to_page).transform_rect_bbox(layout.bounds);
                clip.area.union(shown) != clip.area && layout.bounds.area() > 0.0
            });
            if content.sizing == TextSizing::Fixed
                && layout.size.height > node.size.height + TOLERANCE
            {
                problem(
                    "text_too_long",
                    json!({ "needs_height": layout.size.height.ceil() }),
                );
            } else if let Some(clip) = hidden_by {
                problem("text_cut_off", json!({ "by": ids::layer(clip.frame) }));
            }
        }
        let leads_nowhere = |action: &&Action| {
            let is_gone = match action {
                Action::SetVariable { variable, .. } => {
                    variable.is_none_or(|id| document.variable(id).is_none())
                }
                Action::SetMode { mode } => mode.is_none(),
                _ => false,
            };
            let mut page = self.page.iter();
            is_gone || page.any(|page| !document.is_possible(*page, action))
        };
        let mut actions = node.interactions.iter().flat_map(|all| all.all_actions());
        if actions.any(|action| leads_nowhere(&action)) {
            problem("link_without_target", json!({}));
        }
        // What an instance shows is decided in its component.
        if document.origin(id).is_none() {
            self.count_colors(id);
        }
        let mut clips = clips.to_vec();
        if node.kind == (NodeKind::Frame { clip: true }) {
            let mut area = node.size.to_rect().inflate(TOLERANCE, TOLERANCE);
            let [scrolls_x, scrolls_y] = node.scroll.axes();
            if scrolls_x {
                (area.x0, area.x1) = (f64::MIN, f64::MAX);
            }
            if scrolls_y {
                (area.y0, area.y1) = (f64::MIN, f64::MAX);
            }
            clips.push(Clip {
                frame: id,
                to_frame: to_page.inverse(),
                area,
            });
        }
        for child in &node.children {
            self.layer(*child, &clips);
        }
    }

    /// Those that follow neither a variable nor a style.
    fn count_colors(&mut self, id: NodeId) {
        let Some(node) = self.design.editor.document().node(id) else {
            return;
        };
        let mut node = node.clone();
        if node.styles.contains_key(&StyleKind::Fills) {
            node.fills.clear();
        }
        if node.styles.contains_key(&StyleKind::Effects) {
            node.effects.clear();
        }
        for color in node.colors_mut().filter(|color| color.variable.is_none()) {
            let layers = self.colors.entry(color.to_string()).or_default();
            if layers.last() != Some(&id) {
                layers.push(id);
            }
        }
    }
}
