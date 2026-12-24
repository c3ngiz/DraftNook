//! Renaming and deleting what belongs to no single layer: variables, styles and collections.

use draftnook_doc::Op;
use draftnook_editor::{Deletion, keep_groups_together};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ids;
use crate::queue::{Change, Design};
use crate::read::start;
use crate::system::{find_collection, is_name};
use crate::write::commit;

/// Each one looks through the whole design.
const MAX_DELETIONS: usize = 100;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct RenameToken {
    /// A variable such as `v3`, or a style such as `s4`.
    id: String,
    /// `/` creates groups: `surface/card`.
    name: String,
}

pub(crate) fn rename(design: &mut Design, new: &RenameToken) -> Result<Value, String> {
    let name = new.name.trim();
    if !is_name(name) {
        return Err("name: needs 1 to 200 letters".to_owned());
    }
    let taken = || Err(format!("name: \"{}\" already exists", start(name)));
    let document = design.editor.document();
    let op = match find(design, &new.id)? {
        Deletion::Style(id) => {
            let mut all = document.styles().to_vec();
            let kind = document.style(id).map(|style| style.value.kind());
            let is_same = |style: &draftnook_doc::Style| {
                style.id != id && style.name == name && Some(style.value.kind()) == kind
            };
            if all.iter().any(is_same) {
                return taken();
            }
            for style in all.iter_mut().filter(|style| style.id == id) {
                name.clone_into(&mut style.name);
            }
            Op::SetStyles(all)
        }
        Deletion::Variable(id) => {
            let mut all = document.collections().to_vec();
            for collection in &mut all {
                let variables = &mut collection.variables;
                if !variables.iter().any(|variable| variable.id == id) {
                    continue;
                }
                if variables
                    .iter()
                    .any(|other| other.id != id && other.name == name)
                {
                    return taken();
                }
                for variable in variables.iter_mut().filter(|variable| variable.id == id) {
                    name.clone_into(&mut variable.name);
                }
                keep_groups_together(variables);
            }
            Op::SetCollections(all)
        }
        Deletion::Collection(_) | Deletion::Mode(..) => return Err("id: wrong kind".to_owned()),
    };
    let text = format!("Renamed to {}", start(name));
    commit(design, vec![op], text, &[])?;
    Ok(json!({ "id": new.id, "name": name }))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct DeleteTokens {
    /// Variables such as `v3`, and styles such as `s4`.
    #[serde(default)]
    ids: Vec<String>,
    /// The names of collections that go with all their variables.
    #[serde(default)]
    collections: Vec<String>,
}

pub(crate) fn delete(design: &mut Design, old: &DeleteTokens) -> Result<Value, String> {
    let mut deletions = vec![];
    for id in &old.ids {
        deletions.push(find(design, id)?);
    }
    for name in &old.collections {
        let collection = find_collection(design.editor.document(), name)?;
        if collection.id.is_shared() {
            return Err(SHARED.to_owned());
        }
        deletions.push(Deletion::Collection(collection.id));
    }
    if deletions.is_empty() || deletions.len() > MAX_DELETIONS {
        return Err(format!("ids: needs 1 to {MAX_DELETIONS}"));
    }
    let uses = deletions.iter().map(|deletion| {
        let uses = design.editor.uses(*deletion);
        json!({
            "name": design.editor.name_of(*deletion),
            "layers_that_used_it": uses.layers.len(),
        })
    });
    let answer = uses.collect();
    design.editor.delete_for_agent(&deletions);
    design.changes.push(Change {
        text: "Deleted variables or styles".to_owned(),
        layers: vec![],
    });
    Ok(answer)
}

const SHARED: &str = "Nothing was changed. This comes from a library. Change it there.";

fn find(design: &Design, id: &str) -> Result<Deletion, String> {
    let document = design.editor.document();
    let is_there = |id: &_| document.variable(*id).is_some();
    if let Some(id) = ids::read_variable(id).filter(is_there) {
        let mut all = document.collections().iter();
        let is_around = |variables: &[draftnook_doc::Variable]| {
            variables.iter().any(|variable| variable.id == id)
        };
        return match all.any(|all| all.id.is_shared() && is_around(&all.variables)) {
            true => Err(SHARED.to_owned()),
            false => Ok(Deletion::Variable(id)),
        };
    }
    let style = ids::read_style(id).filter(|id| document.style(*id).is_some());
    match style {
        Some(id) if id.is_shared() => Err(SHARED.to_owned()),
        Some(id) => Ok(Deletion::Style(id)),
        None => Err(format!(
            "There is no variable or style \"{}\". Use list_variables or list_styles.",
            start(id)
        )),
    }
}
