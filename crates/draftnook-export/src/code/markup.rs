//! Writes elements inside of each other: HTML, and the two languages for components that look
//! like it.

use super::components::{Component, Param, Value, differences};
use super::css::{self, Sheet, Style};
use super::model::{Content, Element, Model};
use super::{Lines, kebab, tailwind};

/// Without the rules that every browser adds, and without other letter shapes for large texts,
/// which would make lines shorter than in the design.
const RESET: &str = "* { box-sizing: border-box; margin: 0; font-optical-sizing: none; }";

/// Where the look of an element is written.
enum Classes {
    /// In a sheet, under a name.
    Css(Sheet),
    /// In the element itself.
    Tailwind,
}

#[derive(Clone, Copy, PartialEq)]
enum Syntax {
    Html,
    React,
    Vue,
}

struct Writer<'a> {
    model: &'a Model,
    syntax: Syntax,
    classes: Classes,
    /// Empty for HTML, which has none.
    components: Vec<Component<'a>>,
    /// The names of the components that were used since this was cleared.
    used: Vec<String>,
}

/// A page that shows nothing but this layer.
pub(crate) fn html(model: &Model) -> String {
    // The sheet comes first in the page, but needs the elements.
    let mut writer = Writer::new(model, Syntax::Html, false, vec![]);
    let mut elements = Lines::default();
    writer.element(&model.root, None, 0, &mut vec![], &mut elements);
    let mut lines = Lines::default();
    lines.add("<!doctype html>");
    lines.add("<meta charset=\"utf-8\">");
    lines.block("<style>", "</style>", |lines| writer.sheet(lines));
    lines.text + &elements.text
}

pub(crate) fn html_with_tailwind(model: &Model) -> String {
    let mut writer = Writer::new(model, Syntax::Html, true, vec![]);
    let mut lines = Lines::default();
    if !model.variables.is_empty() {
        lines.block("<style>", "</style>", |lines| writer.sheet(lines));
    }
    writer.element(&model.root, None, 0, &mut vec![], &mut lines);
    lines.text
}

pub(crate) fn react(model: &Model, components: Vec<Component>, tailwind: bool) -> String {
    let mut writer = Writer::new(model, Syntax::React, tailwind, components);
    let sheet_name = format!("{}.css", kebab(&model.root.node.name));
    let has_sheet = !tailwind || !model.variables.is_empty();
    let mut lines = Lines::default();
    if has_sheet {
        lines.add(format!("import \"./{sheet_name}\";"));
    }
    for index in 0..writer.components.len() {
        let component = &writer.components[index];
        let mut params: Vec<_> = component
            .params
            .iter()
            .map(|param| {
                format!(
                    "{} = {}",
                    param.name,
                    param.default.literal(model, Syntax::React)
                )
            })
            .collect();
        if component.id.is_some() {
            params.insert(0, "className = \"\"".to_owned());
        }
        let params = match params.is_empty() {
            true => String::new(),
            false => format!("{{ {} }}", params.join(", ")),
        };
        let start = format!("export function {}({params}) {{", component.name);
        let element = component.element;
        if !lines.text.is_empty() {
            lines.add("");
        }
        if tailwind {
            // In front of the outer element, there is no room for a comment.
            element
                .notes
                .iter()
                .for_each(|note| lines.add(format!("// {note}")));
        }
        lines.block(&start, "}", |lines| {
            lines.block("return (", ");", |lines| {
                writer.element(element, None, index, &mut vec![], lines);
            });
        });
    }
    if has_sheet {
        lines.add("");
        lines.add(format!("/* {sheet_name} */"));
        writer.sheet(&mut lines);
    }
    lines.text
}

pub(crate) fn vue(model: &Model, components: Vec<Component>, tailwind: bool) -> String {
    let mut writer = Writer::new(model, Syntax::Vue, tailwind, components);
    let mut files = vec![];
    for index in 0..writer.components.len() {
        let (name, element) = (
            writer.components[index].name.clone(),
            writer.components[index].element,
        );
        writer.used.clear();
        let mut template = Lines::default();
        template.block("<template>", "</template>", |lines| {
            writer.element(element, None, index, &mut vec![], lines);
        });
        let mut lines = Lines::default();
        lines.add(format!("<!-- {name}.vue -->"));
        let params = &writer.components[index].params;
        if !writer.used.is_empty() || !params.is_empty() {
            lines.add("<script setup>");
            for name in &writer.used {
                lines.add(format!("import {name} from \"./{name}.vue\";"));
            }
            if !params.is_empty() {
                lines.block("defineProps({", "});", |lines| {
                    for param in params {
                        let kind = match param.default {
                            Value::Hidden(_) => "Boolean",
                            Value::Text(_) | Value::Picture(_) => "String",
                        };
                        let default = param.default.literal(model, Syntax::Vue);
                        let name = &param.name;
                        lines.add(format!("{name}: {{ type: {kind}, default: {default} }},"));
                    }
                });
            }
            lines.add("</script>");
            lines.add("");
        }
        lines.text += &template.text;
        files.push(lines);
    }
    // The first file is the one that uses the others, so it has the styles of all.
    if !tailwind || !model.variables.is_empty() {
        files[0].add("");
        files[0].block("<style>", "</style>", |lines| writer.sheet(lines));
    }
    let files: Vec<_> = files.into_iter().map(|lines| lines.text).collect();
    files.join("\n")
}

impl<'a> Writer<'a> {
    fn new(
        model: &'a Model,
        syntax: Syntax,
        tailwind: bool,
        components: Vec<Component<'a>>,
    ) -> Self {
        Self {
            model,
            syntax,
            classes: match tailwind {
                true => Classes::Tailwind,
                false => Classes::Css(css::variables(model)),
            },
            components,
            used: vec![],
        }
    }

    fn sheet(&self, lines: &mut Lines) {
        match &self.classes {
            Classes::Css(sheet) => {
                lines.add(RESET);
                lines.add("");
                lines.add_all(&sheet.to_string());
            }
            Classes::Tailwind => lines.add_all(&css::variables(self.model).to_string()),
        }
    }

    /// The parameter of the component with this index that decides about an element.
    fn param(&self, index: usize, path: &[usize], value: &Value) -> Option<&Param> {
        let mut params = self.components.get(index)?.params.iter();
        params.find(|param| param.path == path && param.default.kind() == value.kind())
    }

    /// `path` leads from the component with the index to `this`.
    fn element(
        &mut self,
        this: &Element,
        parent: Option<&Element>,
        index: usize,
        path: &mut Vec<usize>,
        lines: &mut Lines,
    ) {
        if this.hidden {
            return;
        }
        let shown = self.param(index, path, &Value::Hidden(false));
        let shown = shown.map(|param| param.name.clone());
        match (self.syntax, shown) {
            (Syntax::React, Some(name)) => {
                lines.block(&format!("{{{name} && ("), ")}", |lines| {
                    self.shown(this, parent, index, path, "", lines);
                });
            }
            (_, Some(name)) => {
                let condition = format!(" v-if=\"{name}\"");
                self.shown(this, parent, index, path, &condition, lines);
            }
            (_, None) => self.shown(this, parent, index, path, "", lines),
        }
    }

    fn shown(
        &mut self,
        this: &Element,
        parent: Option<&Element>,
        index: usize,
        path: &mut Vec<usize>,
        condition: &str,
        lines: &mut Lines,
    ) {
        let is_root = path.is_empty();
        if let Classes::Tailwind = self.classes
            && !(is_root && self.syntax == Syntax::React)
        {
            // The other way, they are in the sheet.
            for note in &this.notes {
                lines.add(match self.syntax {
                    Syntax::React => format!("{{/* {note} */}}"),
                    Syntax::Html | Syntax::Vue => format!("<!-- {note} -->"),
                });
            }
        }
        if !is_root && let Some(call) = self.call(this, parent, index, path) {
            lines.add(format!("<{call}{condition} />"));
            return;
        }
        // The place is up to whoever uses the component.
        let is_component = is_root && self.components.get(index).is_some_and(|c| c.id.is_some());
        let style = match is_component {
            true => css::look(self.model, this),
            false => css::style(self.model, this, parent),
        };
        let name = match is_component {
            true => self.components[index].name.clone(),
            false => this.node.name.clone(),
        };
        let class = self.class(&name, this, style);
        let class = match self.syntax {
            Syntax::React if is_component && class.is_empty() => {
                " className={className}".to_owned()
            }
            Syntax::React if is_component => {
                let class = class.replace('\\', "\\\\");
                format!(" className={{`{class} ${{className}}`}}")
            }
            _ => self.class_attribute(&class),
        };
        let attributes = format!("{class}{condition}");
        match &this.content {
            Content::Picture(picture, _) => {
                let value = Value::Picture(*picture);
                let source = match self.param(index, path, &value) {
                    Some(param) => self.pass("src", &param.name),
                    None => self.attribute("src", &value),
                };
                // In HTML, an element without content has no end. The others need one.
                let end = if self.syntax == Syntax::Html {
                    ""
                } else {
                    " /"
                };
                lines.add(format!("<img{attributes} {source} alt=\"\"{end}>"));
            }
            Content::Text(content) => {
                let value = Value::Text(content.text.clone());
                let text = match (self.param(index, path, &value), self.syntax) {
                    (Some(param), Syntax::React) => format!("{{{}}}", param.name),
                    (Some(param), _) => format!("{{{{ {} }}}}", param.name),
                    (None, syntax) => escape(&content.text, syntax),
                };
                lines.add(format!("<div{attributes}>{text}</div>"));
            }
            Content::Children(children) => {
                let start = format!("<div{attributes}>");
                if children.iter().all(|child| child.hidden) {
                    lines.add(start + "</div>");
                    return;
                }
                lines.block(&start, "</div>", |lines| {
                    for (child, element) in children.iter().enumerate() {
                        path.push(child);
                        self.element(element, Some(this), index, path, lines);
                        path.pop();
                    }
                });
            }
        }
    }

    /// `None` if the element is not an instance, or too different from its component.
    fn call(
        &mut self,
        this: &Element,
        parent: Option<&Element>,
        index: usize,
        path: &[usize],
    ) -> Option<String> {
        let id = this.component?;
        let inner = self
            .components
            .iter()
            .position(|component| component.id == Some(id))?;
        differences(self.model, this)?;
        let place = css::place(self.model, this, parent);
        let class = self.class(&this.node.name, this, place);
        let mut text = self.components[inner].name.clone();
        if !self.used.contains(&text) {
            self.used.push(text.clone());
        }
        text += &self.class_attribute(&class);
        for param in &self.components[inner].params {
            // An element inside of a hidden one has no value.
            let Some(value) = param.value_in(this) else {
                continue;
            };
            let outer = [path, &param.path].concat();
            if let Some(outer) = self.param(index, &outer, &value) {
                text += &format!(" {}", self.pass(&param.name, &outer.name));
            } else if value != param.default {
                text += &format!(" {}", self.attribute(&param.name, &value));
            }
        }
        Some(text)
    }

    /// The name of a class, or the classes of Tailwind.
    fn class(&mut self, name: &str, element: &Element, style: Style) -> String {
        match &mut self.classes {
            Classes::Css(sheet) => sheet.class(self.model, name, element, style),
            Classes::Tailwind => tailwind::classes(&style),
        }
    }

    fn class_attribute(&self, class: &str) -> String {
        match self.syntax {
            _ if class.is_empty() => String::new(),
            Syntax::React => format!(" className=\"{class}\""),
            Syntax::Html | Syntax::Vue => format!(" class=\"{class}\""),
        }
    }

    /// An attribute with the value of a parameter.
    fn pass(&self, name: &str, param: &str) -> String {
        match self.syntax {
            Syntax::React => format!("{name}={{{param}}}"),
            Syntax::Html | Syntax::Vue => format!(":{name}=\"{param}\""),
        }
    }

    fn attribute(&self, name: &str, value: &Value) -> String {
        match (value, self.syntax) {
            (Value::Hidden(_), _) => self.pass(name, &value.literal(self.model, self.syntax)),
            (Value::Picture(index), _) => format!("{name}=\"{}\"", self.model.pictures[*index].0),
            (Value::Text(text), Syntax::React) if text.contains(['"', '&', '\n']) => {
                format!("{name}={{{}}}", value.literal(self.model, self.syntax))
            }
            (Value::Text(text), Syntax::React) => format!("{name}=\"{text}\""),
            (Value::Text(text), _) => {
                let text = escape_html(text).replace('"', "&quot;");
                format!("{name}=\"{text}\"")
            }
        }
    }
}

impl Param {
    fn value_in(&self, instance: &Element) -> Option<Value> {
        let element = instance.at(&self.path)?;
        Some(match (&self.default, &element.content) {
            (Value::Hidden(_), _) => Value::Hidden(element.hidden),
            _ if element.hidden => return None,
            (_, Content::Text(content)) => Value::Text(content.text.clone()),
            (_, Content::Picture(index, _)) => Value::Picture(*index),
            (_, Content::Children(_)) => return None,
        })
    }
}

impl Value {
    /// In JavaScript.
    fn literal(&self, model: &Model, syntax: Syntax) -> String {
        match self {
            Self::Text(text) if syntax == Syntax::React => format!("{text:?}"),
            Self::Text(text) => string(text),
            Self::Picture(index) => format!("{:?}", model.pictures[*index].0),
            // The parameter says whether something is there.
            Self::Hidden(hidden) => (!hidden).to_string(),
        }
    }
}

fn escape(text: &str, syntax: Syntax) -> String {
    // React and Vue join lines and spaces, but not in a value of JavaScript.
    let is_plain = !text.contains(['\n', '\t']) && !text.contains("  ") && text.trim() == text;
    match syntax {
        Syntax::Html => escape_html(text),
        Syntax::React if is_plain && !text.contains(['<', '>', '{', '}', '&']) => text.to_owned(),
        Syntax::React => format!("{{{text:?}}}"),
        Syntax::Vue if is_plain && !text.contains("{{") => escape_html(text),
        Syntax::Vue => format!("{{{{ {} }}}}", string(text)),
    }
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A text in JavaScript that also means nothing to the HTML around it.
fn string(text: &str) -> String {
    let letters = text.chars().map(|letter| match letter {
        '\n' => "\\n".to_owned(),
        '"' | '\\' => format!("\\{letter}"),
        '<' | '>' | '{' | '}' | '&' | '\u{2028}' | '\u{2029}' => {
            format!("\\u{:04X}", u32::from(letter))
        }
        _ if letter.is_control() => format!("\\u{:04X}", u32::from(letter)),
        _ => letter.to_string(),
    });
    format!("\"{}\"", letters.collect::<String>())
}
