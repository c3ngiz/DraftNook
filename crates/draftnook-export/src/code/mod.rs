//! Turns a layer into code. `model` finds out what the layer is, and every other file only
//! knows how to write that in one language.

mod css;
mod markup;
mod model;
mod tailwind;

use std::fmt;

use draftnook_doc::{Document, NodeId};
use draftnook_text::Fonts;

use model::Model;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Css,
    Html,
    /// HTML with the classes of Tailwind.
    Tailwind,
}

impl Language {
    pub const ALL: [(Self, &str); 3] = [
        (Self::Css, "CSS"),
        (Self::Html, "HTML"),
        (Self::Tailwind, "Tailwind"),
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
        Language::Tailwind => markup::tailwind(&model),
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
