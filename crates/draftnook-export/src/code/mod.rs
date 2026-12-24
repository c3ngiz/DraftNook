//! Turns a layer into code. `model` finds out what the layer is, and every other file only
//! knows how to write that in one language.

mod components;
mod compose;
mod css;
mod flutter;
mod markup;
mod model;
mod native;
mod swiftui;
mod tailwind;

use std::fmt;

use draftnook_doc::{Document, NodeId};
use draftnook_text::Fonts;

use components::components;
pub(crate) use css::blend_name;
use model::Model;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Css,
    Html,
    /// HTML with the classes of Tailwind.
    Tailwind,
    React,
    ReactTailwind,
    Vue,
    VueTailwind,
    SwiftUi,
    Compose,
    Flutter,
}

impl Language {
    pub const ALL: [(Self, &str); 10] = [
        (Self::Css, "CSS"),
        (Self::Html, "HTML"),
        (Self::Tailwind, "Tailwind"),
        (Self::React, "React"),
        (Self::ReactTailwind, "React with Tailwind"),
        (Self::Vue, "Vue"),
        (Self::VueTailwind, "Vue with Tailwind"),
        (Self::SwiftUi, "SwiftUI"),
        (Self::Compose, "Jetpack Compose"),
        (Self::Flutter, "Flutter"),
    ];
}

#[derive(Debug, Clone, PartialEq)]
pub struct Code {
    pub text: String,
    /// What the text shows as pictures, because it is not made of boxes and texts: the
    /// names of the SVG files, and the layers for them.
    pub pictures: Vec<(String, NodeId)>,
}

/// The layer with everything inside of it. The document must be resolved, and laid out by
/// `draftnook_scene::laid_out`. `None` for a hidden layer.
pub fn code(document: &Document, id: NodeId, fonts: &Fonts, language: Language) -> Option<Code> {
    let model = Model::new(document, id, fonts)?;
    let text = match language {
        Language::Css => css::sheet(&model).to_string(),
        Language::Html => markup::html(&model),
        Language::Tailwind => markup::html_with_tailwind(&model),
        Language::React | Language::ReactTailwind => {
            let tailwind = language == Language::ReactTailwind;
            markup::react(&model, components(&model, document), tailwind)
        }
        Language::Vue | Language::VueTailwind => {
            let tailwind = language == Language::VueTailwind;
            markup::vue(&model, components(&model, document), tailwind)
        }
        Language::SwiftUi => swiftui::swiftui(&model),
        Language::Compose => compose::compose(&model),
        Language::Flutter => flutter::flutter(&model),
    };
    Some(Code {
        text,
        pictures: model.pictures,
    })
}

/// Lines of code that know how deep they are.
#[derive(Default)]
struct Lines {
    text: String,
    depth: usize,
}

impl Lines {
    fn add(&mut self, line: impl fmt::Display) {
        let line = line.to_string();
        if !line.is_empty() {
            self.text.push_str(&"  ".repeat(self.depth));
            self.text.push_str(&line);
        }
        self.text.push('\n');
    }

    fn add_all(&mut self, text: &str) {
        text.lines().for_each(|line| self.add(line));
    }

    /// Lines between two others, one step deeper.
    fn block(&mut self, start: &str, end: &str, content: impl FnOnce(&mut Self)) {
        self.add(start);
        self.depth += 1;
        content(self);
        self.depth -= 1;
        self.add(end);
    }
}

/// At most two digits after the point.
fn number(value: f64) -> String {
    // Adding 0 turns -0 into 0.
    ((value * 100.0).round() / 100.0 + 0.0).to_string()
}

/// The words of a name: letters and numbers that every language allows.
fn words(name: &str) -> Vec<String> {
    let mut words = vec![];
    let mut word = String::new();
    let mut last_is_small = false;
    for letter in name.chars() {
        // "fontSize" has two words.
        let starts = letter.is_ascii_uppercase() && last_is_small;
        if (starts || !letter.is_ascii_alphanumeric()) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if letter.is_ascii_alphanumeric() {
            word.push(letter.to_ascii_lowercase());
        }
        last_is_small = letter.is_ascii_lowercase();
    }
    if !word.is_empty() {
        words.push(word);
    }
    // The name of a text can be the entire text.
    words.truncate(4);
    words
}

/// `surface-card`
fn kebab(name: &str) -> String {
    let name = words(name).join("-");
    match name.chars().next() {
        None => "layer".to_owned(),
        Some(first) if first.is_ascii_digit() => format!("n{name}"),
        Some(_) => name,
    }
}

/// `surfaceCard`
fn camel(name: &str) -> String {
    let mut words = words(name).into_iter();
    let first = words.next().unwrap_or_else(|| "layer".to_owned());
    let first = match first.starts_with(|letter: char| letter.is_ascii_digit()) {
        true => format!("n{first}"),
        false => first,
    };
    first + &words.map(|word| capital(&word)).collect::<String>()
}

/// `SurfaceCard`
fn pascal(name: &str) -> String {
    capital(&camel(name))
}

fn capital(word: &str) -> String {
    let (first, rest) = word.split_at(word.len().min(1));
    first.to_ascii_uppercase() + rest
}

/// Adds a number if the name is taken already, or a word of a language.
fn unique(name: String, taken: &mut Vec<String>) -> String {
    let is_free = |name: &String| !taken.contains(name) && !KEYWORDS.contains(&name.as_str());
    let numbers = (2..).map(|number| format!("{name}{number}"));
    let mut names = std::iter::once(name.clone()).chain(numbers);
    // The numbers never end.
    let name = names.find(is_free).unwrap_or_default();
    taken.push(name.clone());
    name
}

/// Words with a meaning in one of the languages that could be the name of a layer.
const KEYWORDS: [&str; 28] = [
    "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else",
    "enum", "export", "false", "for", "function", "if", "import", "in", "new", "null", "return",
    "switch", "this", "true", "try", "var", "while", "with",
];
