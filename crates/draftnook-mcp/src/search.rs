//! Finds layers, so that an agent does not have to read the whole design.

use std::collections::BTreeSet;

use draftnook_doc::NodeId;
use draftnook_editor::Deletion;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ids;
use crate::queue::Design;
use crate::read::{find, find_page, kind_of, paged, start};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct FindLayers {
    /// A part of the name of the layer.
    name: Option<String>,
    /// A part of what a text says. Only this also finds layers inside of instances.
    text: Option<String>,
    /// Only layers of this kind, such as `text`, `frame` or `instance`.
    kind: Option<String>,
    /// Only instances of this component.
    component: Option<String>,
    /// Only layers that use this variable, such as `v3`.
    variable: Option<String>,
    /// Only layers inside of this layer. Without it, everywhere on the page.
    parent: Option<String>,
    /// Only on this page. Without it, everywhere.
    page: Option<String>,
    /// Leaves out this many layers, if there are too many for one answer.
    #[serde(default)]
    skip: usize,
    /// Only these. A script looks for properties first, and for the rest here.
    #[serde(skip)]
    pub in_instances: bool,
    #[serde(skip)]
    pub among: Option<BTreeSet<NodeId>>,
}

pub(crate) fn layers(design: &Design, wanted: &FindLayers) -> Result<Value, String> {
    let small = |text: &Option<String>| text.as_ref().map(|text| text.to_lowercase());
    let (name, text, kind) = (
        small(&wanted.name),
        small(&wanted.text),
        small(&wanted.kind),
    );
    let component = wanted.component.as_deref();
    let component = component.map(|id| find(design, id)).transpose()?;
    let users = wanted.variable.as_deref().map(|id| users(design, id));
    let users = users.transpose()?;
    let parent = wanted.parent.as_deref();
    let parent = parent.map(|id| find(design, id)).transpose()?;
    let page = wanted.page.as_deref();
    let page = page.map(|id| find_page(design, id)).transpose()?;
    if name.is_none()
        && text.is_none()
        && kind.is_none()
        && component.is_none()
        && users.is_none()
        && parent.is_none()
        && wanted.among.is_none()
    {
        return Err(
            "Say what to find: name, text, kind, component, variable or parent.".to_owned(),
        );
    }
    let document = design.editor.document();
    let mut found = vec![];
    let pages = document.pages().iter();
    for page in pages.filter(|other| page.is_none_or(|page| page == other.id)) {
        let candidates = match parent {
            Some(scope) if document.page_of(scope) == Some(page.id) => {
                let mut descendants = document.with_all_descendants(&[scope]);
                descendants.retain(|id| *id != scope);
                descendants
            }
            Some(_) => continue,
            None => document.with_all_descendants(&page.children),
        };
        for id in candidates {
            let Some(node) = document.node(id) else {
                continue;
            };
            let origin = document.origin(id);
            let is_part = origin.is_some_and(|origin| origin.instance != id);
            let says = node.kind.texts().iter().map(|content| &content.text);
            let mut says = says.filter(|says| {
                let part = text.as_ref();
                part.is_none_or(|part| says.to_lowercase().contains(part))
            });
            let says = says.next();
            let layer_kind = kind_of(document, id);
            let is_wanted = (text.is_none() && (!is_part || wanted.in_instances)
                || text.is_some() && says.is_some())
                && name
                    .as_ref()
                    .is_none_or(|name| node.name.to_lowercase().contains(name))
                && kind.as_ref().is_none_or(|kind| layer_kind == kind)
                && component.is_none_or(|component| {
                    let shown = document.instance(id);
                    shown.is_some_and(|shown| shown.component == component)
                })
                && users.as_ref().is_none_or(|users| users.contains(&id))
                && wanted
                    .among
                    .as_ref()
                    .is_none_or(|among| among.contains(&id));
            if !is_wanted {
                continue;
            }
            let mut answer = json!({
                "id": ids::layer(id),
                "kind": layer_kind,
                "name": node.name,
                "page": ids::page(page.id),
            });
            if let Some(says) = says {
                answer["text"] = start(says).into();
            }
            if let Some(parent) = node.parent.node() {
                answer["parent"] = ids::layer(parent).into();
            }
            found.push(answer);
        }
    }
    Ok(paged(found, wanted.skip))
}

fn users(design: &Design, variable: &str) -> Result<BTreeSet<NodeId>, String> {
    let id = ids::read_variable(variable);
    let id = id.filter(|id| design.editor.document().variable(*id).is_some());
    let id = id.ok_or("variable: does not exist. Use list_variables.")?;
    let uses = design.editor.uses(Deletion::Variable(id));
    Ok(uses.layers.into_iter().map(|(_, layer)| layer).collect())
}
