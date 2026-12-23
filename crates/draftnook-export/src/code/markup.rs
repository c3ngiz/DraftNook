//! Writes elements inside of each other, the way HTML does.

use super::Lines;
use super::css::{self, Sheet};
use super::model::{Content, Element, Model};

/// Without the rules that every browser adds.
const RESET: &str = "* { box-sizing: border-box; margin: 0; }";

/// A page that shows nothing but this layer.
pub(crate) fn html(model: &Model) -> String {
    let mut sheet = css::sheet(model);
    let mut lines = Lines::default();
    lines.add("<!doctype html>");
    lines.add("<meta charset=\"utf-8\">");
    lines.block("<style>", "</style>", |lines| {
        lines.add(RESET);
        lines.add("");
        for line in sheet.to_string().lines() {
            lines.add(line);
        }
    });
    element(model, &model.root, None, &mut sheet, &mut lines);
    lines.text
}

fn element(
    model: &Model,
    this: &Element,
    parent: Option<&Element>,
    sheet: &mut Sheet,
    lines: &mut Lines,
) {
    let class = sheet.class(model, this, parent);
    match &this.content {
        Content::Picture(index, _) => {
            let file = &model.pictures[*index].0;
            lines.add(format!("<img class=\"{class}\" src=\"{file}\" alt=\"\">"));
        }
        Content::Text(content) => {
            let text = escape(&content.text);
            // Line breaks and spaces count, so nothing may stand around the text.
            lines.add(format!("<div class=\"{class}\">{text}</div>"));
        }
        Content::Children(children) if children.is_empty() => {
            lines.add(format!("<div class=\"{class}\"></div>"));
        }
        Content::Children(children) => {
            let start = format!("<div class=\"{class}\">");
            lines.block(&start, "</div>", |lines| {
                for child in children {
                    element(model, child, Some(this), sheet, lines);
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
