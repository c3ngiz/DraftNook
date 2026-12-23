//! Writes elements inside of each other, the way HTML does.

use super::css::{self, Sheet};
use super::model::{Content, Element, Model};
use super::{Lines, tailwind};

/// Without the rules that every browser adds.
const RESET: &str = "* { box-sizing: border-box; margin: 0; }";

/// A page that shows nothing but this layer.
pub(crate) fn html(model: &Model) -> String {
    let sheet = css::sheet(model);
    let mut lines = Lines::default();
    lines.add("<!doctype html>");
    lines.add("<meta charset=\"utf-8\">");
    lines.block("<style>", "</style>", |lines| {
        lines.add(RESET);
        lines.add("");
        lines.add_all(&sheet.to_string());
    });
    let mut classes = Classes::Css(sheet);
    element(model, &model.root, None, &mut classes, &mut lines);
    lines.text
}

pub(crate) fn tailwind(model: &Model) -> String {
    let mut lines = Lines::default();
    if !model.variables.is_empty() {
        let variables = css::variables(model).to_string();
        lines.block("<style>", "</style>", |lines| lines.add_all(&variables));
    }
    element(model, &model.root, None, &mut Classes::Tailwind, &mut lines);
    lines.text
}

/// Where the look of an element is written.
enum Classes {
    /// In a sheet, under a name.
    Css(Sheet),
    /// In the element itself.
    Tailwind,
}

impl Classes {
    fn of(&mut self, model: &Model, element: &Element, parent: Option<&Element>) -> String {
        match self {
            Self::Css(sheet) => sheet.class(model, element, parent),
            Self::Tailwind => tailwind::classes(&css::style(model, element, parent)),
        }
    }
}

fn element(
    model: &Model,
    this: &Element,
    parent: Option<&Element>,
    classes: &mut Classes,
    lines: &mut Lines,
) {
    let class = classes.of(model, this, parent);
    if let Classes::Tailwind = classes {
        // The other way, they are in the sheet.
        for note in &this.notes {
            lines.add(format!("<!-- {note} -->"));
        }
    }
    match &this.content {
        Content::Picture(index, _) => {
            let file = &model.pictures[*index].0;
            lines.add(format!("<img class=\"{class}\" src=\"{file}\" alt=\"\">"));
        }
        Content::Text(content) => {
            // Line breaks and spaces count, so nothing may stand around the text.
            let text = escape(&content.text);
            lines.add(format!("<div class=\"{class}\">{text}</div>"));
        }
        Content::Children(children) if children.is_empty() => {
            lines.add(format!("<div class=\"{class}\"></div>"));
        }
        Content::Children(children) => {
            let start = format!("<div class=\"{class}\">");
            lines.block(&start, "</div>", |lines| {
                for child in children {
                    element(model, child, Some(this), classes, lines);
                }
            });
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
