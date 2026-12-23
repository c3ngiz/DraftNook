//! Reads design tokens, also those of other programs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use draftnook_doc::{
    Collection, Color, Document, Mode, Op, Variable, VariableId, VariableKind, VariableValue,
};
use serde_json::{Map, Value};

use super::{EXTENSION, ROOT, TokenFile, name_of, paths};

/// How many pixels browsers use for the unit `rem`.
const REM: f64 = 16.0;

/// The document with the variables of the files.
pub struct TokenImport {
    pub document: Document,
    /// What was left out, for a message.
    pub unsupported: BTreeSet<String>,
}

/// Why nothing was imported, as a sentence.
#[derive(Debug, PartialEq)]
pub struct TokenError(String);

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TokenError {}

#[derive(Clone, Copy)]
struct Origin<'a> {
    /// Tokens of the same file are found first.
    file: usize,
    collection: &'a str,
    /// `None` for files of other programs. They count for the first mode.
    mode: Option<&'a str>,
    /// How many parts of a path are not in the name of the variable.
    skipped: usize,
}

struct Token<'a> {
    origin: Origin<'a>,
    /// As it is written in references.
    path: String,
    name: String,
    /// Its own type, or that of its group.
    kind: Option<&'a str>,
    value: &'a Value,
}

/// Where a reference leads.
#[derive(Clone, Copy)]
enum Target {
    Token(usize),
    /// A variable that the document already has.
    Variable(VariableId),
}

/// Changes variables with the same names, and adds the others. The document is not changed.
pub fn import_tokens(document: &Document, files: &[TokenFile]) -> Result<TokenImport, TokenError> {
    let mut contents = vec![];
    for file in files {
        match serde_json::from_str(&file.text) {
            Ok(Value::Object(content)) => contents.push(content),
            Ok(_) => return Err(TokenError(format!("{} contains no tokens.", file.name))),
            Err(error) => {
                let text = format!("{} is damaged: {error}.", file.name);
                return Err(TokenError(text));
            }
        }
    }
    let mut reader = Reader::default();
    for (index, (file, content)) in files.iter().zip(&contents).enumerate() {
        reader.read_file(index, &file.name, content);
    }
    let paths = paths(document.collections()).into_iter();
    reader.known = paths.map(|(id, path)| (path.join("."), id)).collect();
    reader.import(document)
}

#[derive(Default)]
struct Reader<'a> {
    tokens: Vec<Token<'a>>,
    /// The places of the variables in the document.
    known: BTreeMap<String, VariableId>,
    unsupported: BTreeSet<String>,
}

impl<'a> Reader<'a> {
    fn read_file(&mut self, file: usize, name: &'a str, content: &'a Map<String, Value>) {
        for (key, value) in content {
            // Our own files have a group for each collection.
            let own = value.get("$extensions").and_then(|all| all.get(EXTENSION));
            let text = |key| own?.get(key)?.as_str();
            let origin = Origin {
                file,
                collection: text("collection").unwrap_or(name),
                mode: text("mode"),
                skipped: usize::from(text("collection").is_some()),
            };
            let kind = content.get("$type").and_then(Value::as_str);
            self.read(origin, value, kind, &mut vec![key.clone()]);
        }
    }

    /// Reads a group or token with everything inside.
    fn read(
        &mut self,
        origin: Origin<'a>,
        value: &'a Value,
        kind: Option<&'a str>,
        path: &mut Vec<String>,
    ) {
        let key = path.last().map(String::as_str).unwrap_or_default();
        if key.starts_with('$') && key != ROOT {
            if ["$extends", "$ref"].contains(&key) {
                self.unsupported.insert(key.to_owned());
            }
            return;
        }
        let Some(content) = value.as_object() else {
            self.unsupported.insert(path.join("."));
            return;
        };
        let kind = content.get("$type").and_then(Value::as_str).or(kind);
        let Some(value) = content.get("$value") else {
            for (key, value) in content {
                path.push(key.clone());
                self.read(origin, value, kind, path);
                path.pop();
            }
            return;
        };
        let own = content
            .get("$extensions")
            .and_then(|all| all.get(EXTENSION));
        let own = own.and_then(|own| own.get("name")?.as_str());
        let name = own.map_or_else(|| name_of(&path[origin.skipped..]), str::to_owned);
        self.tokens.push(Token {
            origin,
            path: path.join("."),
            name,
            kind,
            value,
        });
    }

    /// The place that a value like `{color.accent}` leads to.
    fn target(&self, token: &Token) -> Result<Option<Target>, TokenError> {
        let text = token.value.as_str();
        let path = text.and_then(|text| text.strip_prefix('{')?.strip_suffix('}'));
        let Some(path) = path else {
            return Ok(None);
        };
        let tokens = self.tokens.iter().enumerate();
        let same: Vec<_> = tokens.filter(|(_, other)| other.path == path).collect();
        let mut own = same.iter();
        let own = own.find(|(_, other)| other.origin.file == token.origin.file);
        if let Some((index, _)) = own.or(same.first()) {
            return Ok(Some(Target::Token(*index)));
        }
        match self.known.get(path) {
            Some(id) => Ok(Some(Target::Variable(*id))),
            // A text can look like that as well.
            None if token.kind == Some("string") => Ok(None),
            None => Err(TokenError(format!(
                "“{}” points to “{path}”, which does not exist.",
                token.path
            ))),
        }
    }

    /// The real value at the end of all references. `None` if it is not supported.
    fn value(
        &self,
        mut index: usize,
        document: &Document,
        unsupported: &mut BTreeSet<String>,
    ) -> Result<Option<VariableValue>, TokenError> {
        for _ in 0..self.tokens.len() {
            let token = &self.tokens[index];
            match self.target(token)? {
                Some(Target::Token(next)) => index = next,
                Some(Target::Variable(id)) => {
                    return Ok(document.variable(id).map(|all| all.kind.default_value()));
                }
                None => return plain_value(token, unsupported),
            }
        }
        let path = &self.tokens[index].path;
        Err(TokenError(format!("“{path}” points back to itself.")))
    }

    fn import(mut self, document: &Document) -> Result<TokenImport, TokenError> {
        let mut document = document.clone();
        let mut collections = document.collections().to_vec();
        let mut unsupported = std::mem::take(&mut self.unsupported);
        // First every variable gets its ID, because references can lead to later ones.
        let mut found = vec![];
        let mut ids = BTreeMap::new();
        for (index, token) in self.tokens.iter().enumerate() {
            let Some(value) = self.value(index, &document, &mut unsupported)? else {
                continue;
            };
            let Some(kind) = value.kind() else {
                continue;
            };
            let place = place(&mut document, &mut collections, token, kind)?;
            ids.insert(index, place.2);
            found.push((index, value, place));
        }
        for (index, value, (collection, mode, id)) in found {
            let value = match self.target(&self.tokens[index])? {
                Some(Target::Token(target)) => ids.get(&target).copied().map(VariableValue::Alias),
                Some(Target::Variable(id)) => Some(VariableValue::Alias(id)),
                None => Some(value),
            };
            let mut variables = collections[collection].variables.iter_mut();
            if let (Some(value), Some(variable)) = (value, variables.find(|all| all.id == id)) {
                variable.values.insert(mode, value);
            }
        }
        for collection in &mut collections {
            complete(collection);
        }
        let result = document.apply(Op::SetCollections(collections));
        result.map_err(|error| TokenError(format!("The tokens do not fit: {error}.")))?;
        Ok(TokenImport {
            document,
            unsupported,
        })
    }
}

/// Finds or creates the variable. The numbers are the index of its collection and the IDs of
/// the mode and the variable.
fn place(
    document: &mut Document,
    collections: &mut Vec<Collection>,
    token: &Token,
    kind: VariableKind,
) -> Result<(usize, draftnook_doc::ModeId, VariableId), TokenError> {
    // Copies of a library can only be changed there.
    let mut all = collections.iter();
    let index = all.position(|all| all.name == token.origin.collection && !all.id.is_shared());
    let index = index.unwrap_or_else(|| {
        collections.push(Collection {
            id: document.reserve_collection_id(),
            name: token.origin.collection.to_owned(),
            modes: vec![],
            variables: vec![],
        });
        collections.len() - 1
    });
    let collection = &mut collections[index];
    let mut modes = collection.modes.iter();
    let mode = match token.origin.mode {
        Some(name) => modes.find(|mode| mode.name == name),
        None => modes.next(),
    };
    let mode = match mode {
        Some(mode) => mode.id,
        None => {
            let id = document.reserve_mode_id();
            let name = token.origin.mode.unwrap_or("Mode 1").to_owned();
            collection.modes.push(Mode { id, name });
            id
        }
    };
    let mut variables = collection.variables.iter();
    let id = match variables.find(|variable| variable.name == token.name) {
        Some(variable) if variable.kind != kind => {
            let text = format!("“{}” has another type in this file.", token.path);
            return Err(TokenError(text));
        }
        Some(variable) => variable.id,
        None => {
            let id = document.reserve_variable_id();
            collection.variables.push(Variable {
                id,
                name: token.name.clone(),
                kind,
                values: BTreeMap::new(),
            });
            id
        }
    };
    Ok((index, mode, id))
}

/// A variable needs a value in every mode. Where the files have none, the first one counts.
fn complete(collection: &mut Collection) {
    for variable in &mut collection.variables {
        let mut modes = collection.modes.iter();
        let first = modes
            .find_map(|mode| variable.values.get(&mode.id))
            .cloned();
        let first = first.unwrap_or(variable.kind.default_value());
        for mode in &collection.modes {
            let value = variable.values.entry(mode.id);
            value.or_insert_with(|| first.clone());
        }
    }
}

fn plain_value(
    token: &Token,
    unsupported: &mut BTreeSet<String>,
) -> Result<Option<VariableValue>, TokenError> {
    let value = token.value;
    let found = match token.kind {
        Some("color") => match color(value) {
            Ok(color) => color.map(VariableValue::Color),
            Err(space) => {
                unsupported.insert(format!("the color space {space}"));
                return Ok(None);
            }
        },
        Some("number") => value.as_f64().map(VariableValue::Number),
        Some("dimension") => dimension(value).map(VariableValue::Number),
        Some("string") => value
            .as_str()
            .map(|text| VariableValue::Text(text.to_owned())),
        Some("boolean") => value.as_bool().map(VariableValue::Boolean),
        Some(other) => {
            unsupported.insert(other.to_owned());
            return Ok(None);
        }
        None => {
            unsupported.insert(format!("{} without a type", token.path));
            return Ok(None);
        }
    };
    match found {
        Some(value) => Ok(Some(value)),
        None => Err(TokenError(format!(
            "The value of “{}” does not fit its type.",
            token.path
        ))),
    }
}

/// `None` if it is no color. An error names a color space that is not supported.
fn color(value: &Value) -> Result<Option<Color>, &str> {
    // Many files still use the form of older drafts.
    if let Some(text) = value.as_str() {
        return Ok(hex(text));
    }
    let alpha = match value.get("alpha") {
        Some(alpha) => alpha.as_f64(),
        None => Some(1.0),
    };
    let Some(alpha) = alpha.filter(|alpha| (0.0..=1.0).contains(alpha)) else {
        return Ok(None);
    };
    let space = value.get("colorSpace").and_then(Value::as_str);
    let components = value.get("components").and_then(Value::as_array);
    let color = match (space, components.map(Vec::as_slice)) {
        (Some("srgb"), Some([red, green, blue])) => {
            let component = |value: &Value| match value.as_str() {
                Some("none") => Some(0.0),
                _ => value.as_f64().filter(|value| (0.0..=1.0).contains(value)),
            };
            let all = [component(red), component(green), component(blue)];
            let [Some(red), Some(green), Some(blue)] = all else {
                return Ok(None);
            };
            Some(Color::new([red as f32, green as f32, blue as f32, 1.0]))
        }
        // The format wants the nearest color there, for programs like this one.
        (Some(space), Some(_)) => match value.get("hex").and_then(Value::as_str) {
            Some(text) => hex(text),
            None if space == "srgb" => None,
            None => return Err(space),
        },
        _ => None,
    };
    Ok(color.map(|color| color.with_alpha(alpha as f32)))
}

/// `#rrggbb`, with two more digits for the opacity if there are some.
fn hex(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    let is_valid = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    let number = u32::from_str_radix(digits, 16).ok().filter(|_| is_valid)?;
    match digits.len() {
        6 => Some(Color::hex(number)),
        8 => {
            let alpha = (number & 0xFF) as f32 / 255.0;
            Some(Color::hex(number >> 8).with_alpha(alpha))
        }
        _ => None,
    }
}

/// In pixels.
fn dimension(value: &Value) -> Option<f64> {
    let number = value.get("value")?.as_f64()?;
    match value.get("unit")?.as_str()? {
        "px" => Some(number),
        "rem" => Some(number * REM),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::export_tokens;
    use super::*;
    use serde_json::json;

    fn file(content: Value) -> TokenFile {
        TokenFile {
            name: "Brand".to_owned(),
            text: content.to_string(),
        }
    }

    /// Kinds, names and values, without IDs. Aliases show the name of their target.
    fn values(document: &Document) -> Vec<(String, String, String, String)> {
        let mut all = vec![];
        for collection in document.collections() {
            for variable in &collection.variables {
                for mode in &collection.modes {
                    let value = match &variable.values[&mode.id] {
                        VariableValue::Alias(id) => document.variable(*id).unwrap().name.clone(),
                        value => format!("{value:?}"),
                    };
                    let collection = collection.name.clone();
                    all.push((collection, mode.name.clone(), variable.name.clone(), value));
                }
            }
        }
        all
    }

    fn import(content: Value) -> Result<TokenImport, String> {
        let result = import_tokens(&Document::new(), &[file(content)]);
        result.map_err(|error| error.to_string())
    }

    #[test]
    fn export_and_import_give_the_same_variables() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/marlow.dnk");
        let original = crate::open(path.as_ref()).unwrap();
        let files = export_tokens(&original);
        let new = import_tokens(&Document::new(), &files).unwrap();
        assert!(new.unsupported.is_empty(), "{:?}", new.unsupported);
        assert_eq!(values(&new.document), values(&original));
        // In the same file, the variables keep their IDs and nothing changes.
        let same = import_tokens(&original, &files).unwrap();
        assert_eq!(same.document.collections(), original.collections());
        // One file is enough if the document has the others.
        let theme = files.iter().find(|file| file.name == "Theme.Dark").unwrap();
        let theme = TokenFile {
            name: theme.name.clone(),
            text: theme
                .text
                .replace("ink.950", "white")
                .replace("Dark", "Dim"),
        };
        let more = import_tokens(&original, &[theme]).unwrap();
        let values = values(&more.document);
        let page = values
            .iter()
            .filter(|(_, _, name, _)| name == "surface/page");
        let page: Vec<_> = page
            .map(|(_, mode, _, value)| (&mode[..], &value[..]))
            .collect();
        assert_eq!(
            page,
            [("Light", "ink/50"), ("Dark", "ink/950"), ("Dim", "white")]
        );
    }

    #[test]
    fn files_of_other_programs() {
        let new = import(json!({
            "$description": "Ignored",
            "color": {
                "$type": "color",
                "$root": { "$value": "#ff000080" },
                "wide": { "$value": {
                    "colorSpace": "display-p3", "components": [1, 0, 0], "hex": "#00ff00"
                } },
                "none": { "$value": { "colorSpace": "srgb", "components": ["none", 1, 0] } },
                "lab": { "$value": { "colorSpace": "lab", "components": [1, 1, 0] } },
                "same": { "$value": "{color.lab}" },
                "root": { "$value": "{color.$root}" }
            },
            "gap": { "$type": "dimension", "$value": { "value": 0.5, "unit": "rem" } },
            "text": { "$type": "string", "$value": "{name}" },
            "fast": { "$type": "duration", "$value": { "value": 1, "unit": "s" } },
            "odd": { "$value": 1 }
        }));
        let new = new.unwrap();
        let expected = ["duration", "odd without a type", "the color space lab"];
        assert!(new.unsupported.iter().eq(expected), "{:?}", new.unsupported);
        let red = Color::hex(0xFF0000).with_alpha(128.0 / 255.0);
        let green = Color::hex(0x00FF00);
        let expected = [
            ("color", format!("{:?}", VariableValue::Color(red))),
            ("color/wide", format!("{:?}", VariableValue::Color(green))),
            ("color/none", format!("{:?}", VariableValue::Color(green))),
            ("color/root", "color".to_owned()),
            ("gap", "Number(8.0)".to_owned()),
            ("text", "Text(\"{name}\")".to_owned()),
        ];
        let expected = expected.map(|(name, value)| {
            (
                "Brand".to_owned(),
                "Mode 1".to_owned(),
                name.to_owned(),
                value,
            )
        });
        assert_eq!(values(&new.document), expected);
    }

    #[test]
    fn loops_and_wrong_values_are_refused() {
        let color = |value: Value| json!({ "a": { "$type": "color", "$value": value } });
        let wrong = "The value of “a” does not fit its type.";
        for (content, expected) in [
            (color(json!(1)), wrong),
            (color(json!("#ff")), wrong),
            (color(json!("#+12345")), wrong),
            (
                color(json!({ "colorSpace": "srgb", "components": [2, 0, 0] })),
                wrong,
            ),
            (json!({ "a": { "$type": "number", "$value": "1" } }), wrong),
            (color(json!("{a}")), "“a” points back to itself."),
            (
                color(json!("{b}")),
                "“a” points to “b”, which does not exist.",
            ),
            (json!([]), "Brand contains no tokens."),
        ] {
            assert_eq!(
                import(content.clone()).err().as_deref(),
                Some(expected),
                "{content}"
            );
        }
        let first = import(color(json!("#ffffff"))).unwrap().document;
        let number = file(json!({ "a": { "$type": "number", "$value": 1 } }));
        let error = import_tokens(&first, &[number]).err().unwrap();
        assert_eq!(error.to_string(), "“a” has another type in this file.");
        let huge = json!({ "a": { "$type": "number", "$value": 1e300 } });
        assert!(import(huge).is_err());
    }
}
