//! Design tokens: variables as JSON files that other programs understand.
//!
//! The format is that of the Design Tokens Community Group, version 2025.10
//! (<https://www.designtokens.org/TR/2025.10/format/>). It has no modes, so there is one file
//! for each mode. It also has no texts and booleans. They are written with the types `string`
//! and `boolean`, and strict programs report those.

mod import;

use std::collections::{BTreeMap, BTreeSet};

use draftnook_doc::{Collection, Color, Document, ModeId, VariableId, VariableKind, VariableValue};
use serde_json::{Value, json};

pub use import::{TokenError, TokenImport, import_tokens};

/// The format wants a key of our own for everything that it does not define.
const EXTENSION: &str = "org.draftnook";
/// The value of a group itself, next to the tokens inside.
const ROOT: &str = "$root";
/// Deeper groups stay in the name, because programs limit how deep JSON can be.
const MAX_GROUPS: usize = 20;

pub struct TokenFile {
    /// Of the collection, and of the mode if there are several.
    pub name: String,
    pub text: String,
}

/// One file for each mode of each collection that has variables.
pub fn export_tokens(document: &Document) -> Vec<TokenFile> {
    let paths = paths(document.collections());
    let collections = document.collections().iter();
    let collections = collections.filter(|collection| !collection.variables.is_empty());
    let files = collections.flat_map(|collection| {
        let paths = &paths;
        collection.modes.iter().map(move |mode| TokenFile {
            name: match collection.modes.len() {
                1 => collection.name.clone(),
                _ => format!("{}.{}", collection.name, mode.name),
            },
            text: format!("{:#}\n", tokens(collection, mode.id, &mode.name, paths)),
        })
    });
    files.collect()
}

fn tokens(
    collection: &Collection,
    mode: ModeId,
    mode_name: &str,
    paths: &BTreeMap<VariableId, Vec<String>>,
) -> Value {
    let mut root = json!({});
    for variable in &collection.variables {
        let (Some(path), Some(value)) = (paths.get(&variable.id), variable.values.get(&mode))
        else {
            continue;
        };
        let value = match value {
            VariableValue::Color(color) => color_value(*color),
            VariableValue::Number(number) => json!(number),
            VariableValue::Text(text) => json!(text),
            VariableValue::Boolean(is_true) => json!(is_true),
            VariableValue::Alias(target) => {
                let target = paths.get(target).map(|path| path.join("."));
                json!(format!("{{{}}}", target.unwrap_or_default()))
            }
        };
        let mut token = json!({ "$type": type_name(variable.kind), "$value": value });
        if name_of(&path[1..]) != variable.name {
            token["$extensions"] = json!({ EXTENSION: { "name": variable.name } });
        }
        if let Some(top) = path.first().filter(|top| root.get(top).is_none()) {
            let names = json!({ "collection": collection.name, "mode": mode_name });
            root[top] = json!({ "$extensions": { EXTENSION: names } });
        }
        // An index creates missing groups. `paths` keeps tokens and groups apart.
        let place = path.iter().fold(&mut root, |group, name| &mut group[name]);
        *place = token;
    }
    root
}

fn type_name(kind: VariableKind) -> &'static str {
    match kind {
        VariableKind::Color => "color",
        VariableKind::Number => "number",
        VariableKind::Text => "string",
        VariableKind::Boolean => "boolean",
    }
}

fn color_value(color: Color) -> Value {
    let [red, green, blue, _] = color.to_bytes();
    let mut value = json!({
        "colorSpace": "srgb",
        "components": [short(color.red), short(color.green), short(color.blue)],
    });
    if color.alpha < 1.0 {
        value["alpha"] = json!(short(color.alpha));
    }
    value["hex"] = json!(format!("#{red:02x}{green:02x}{blue:02x}"));
    value
}

/// `0.1` instead of `0.10000000149011612`. Reading it gives the same number again.
fn short(number: f32) -> f64 {
    number.to_string().parse().unwrap_or_default()
}

/// The place of every variable: its collection, its groups and its own name. The names of the
/// format cannot contain everything, and a place cannot be a token and a group.
fn paths(collections: &[Collection]) -> BTreeMap<VariableId, Vec<String>> {
    let mut paths = BTreeMap::new();
    let mut tops = BTreeSet::new();
    for collection in collections {
        let top = free(key(&collection.name), |name| tops.insert(name.to_owned()));
        let variables = collection.variables.iter();
        let all = variables.map(|variable| {
            let names = variable.name.splitn(MAX_GROUPS, '/').map(key);
            (variable.id, names.collect::<Vec<_>>())
        });
        let all: Vec<_> = all.collect();
        let mut used = BTreeSet::new();
        for (_, path) in &all {
            used.extend((1..path.len()).map(|length| path[..length].to_vec()));
        }
        for (id, path) in &all {
            let mut path = path.clone();
            if all.iter().any(|(_, other)| is_inside(other, &path)) {
                path.push(ROOT.to_owned());
            }
            let name = path.pop().unwrap_or_default();
            // `a.b` and `a-b` get the same name.
            let name = free(name, |name| {
                used.insert([&path[..], &[name.to_owned()]].concat())
            });
            path.insert(0, top.clone());
            path.push(name);
            paths.insert(*id, path);
        }
    }
    paths
}

fn is_inside(path: &[String], group: &[String]) -> bool {
    path.len() > group.len() && path.starts_with(group)
}

fn key(name: &str) -> String {
    let name = name.replace(['.', '{', '}'], "-");
    match name.strip_prefix('$') {
        Some(rest) => format!("-{rest}"),
        None => name,
    }
}

/// The name, or the first one with a number that `take` accepts.
fn free(name: String, mut take: impl FnMut(&str) -> bool) -> String {
    if take(&name) {
        return name;
    }
    let name = match name.strip_prefix('$') {
        Some(rest) => rest.to_owned(),
        None => name,
    };
    let mut names = (2..).map(|number| format!("{name} {number}"));
    // The numbers never end.
    names.find(|name| take(name)).unwrap_or_default()
}

/// Of the variable with this place inside of its collection.
fn name_of(path: &[String]) -> String {
    let path = match path {
        [groups @ .., last] if last == ROOT => groups,
        path => path,
    };
    path.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Mode, Op, Variable};

    /// A collection with these variables, all with the same value in its two modes.
    fn document(name: &str, variables: &[(&str, VariableValue)]) -> Document {
        let mut document = Document::new();
        let modes = ["Light", "Dark"].map(|name| Mode {
            id: document.reserve_mode_id(),
            name: name.to_owned(),
        });
        let variables = variables.iter().map(|(name, value)| Variable {
            id: document.reserve_variable_id(),
            name: (*name).to_owned(),
            kind: value.kind().unwrap(),
            values: modes.iter().map(|mode| (mode.id, value.clone())).collect(),
        });
        let variables = variables.collect();
        let collection = Collection {
            id: document.reserve_collection_id(),
            name: name.to_owned(),
            modes: modes.to_vec(),
            variables,
        };
        let op = Op::SetCollections(vec![collection]);
        document.apply(op).unwrap();
        document
    }

    #[test]
    fn unusual_names_stay_apart() {
        let number = |number| VariableValue::Number(number);
        let document = document(
            "$My {set}",
            &[
                ("size", number(1.0)),
                ("size/1.5", number(2.0)),
                ("size/1-5", number(3.0)),
            ],
        );
        let files = export_tokens(&document);
        let names: Vec<_> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["$My {set}.Light", "$My {set}.Dark"]);
        let value: Value = serde_json::from_str(&files[1].text).unwrap();
        let extension = |value: Value| json!({ "org.draftnook": value });
        let expected = json!({ "-My -set-": {
            "$extensions": extension(json!({ "collection": "$My {set}", "mode": "Dark" })),
            "size": {
                "$root": { "$type": "number", "$value": 1.0 },
                "1-5": {
                    "$type": "number",
                    "$value": 2.0,
                    "$extensions": extension(json!({ "name": "size/1.5" })),
                },
                "1-5 2": {
                    "$type": "number",
                    "$value": 3.0,
                    "$extensions": extension(json!({ "name": "size/1-5" })),
                },
            },
        } });
        assert_eq!(value, expected);
    }
}
