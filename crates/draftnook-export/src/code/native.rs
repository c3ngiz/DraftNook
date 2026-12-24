//! What SwiftUI, Jetpack Compose and Flutter have in common: rows and columns, but nothing
//! like the grid, the wrapping or the modes of CSS.

use std::collections::BTreeSet;

use super::model::{Content, Element, Model};
use super::{camel, unique};
use draftnook_doc::kurbo::{Point, Size};
use draftnook_doc::{AutoLayout, Color, Fill, Gradient, Sizing, VariableId, VariableValue};

/// We do not run these languages, so nobody has seen the result yet.
pub(crate) const NOTICE: [&str; 2] = [
    "// This is a starting point. It was never compiled.",
    "// Add the font and the pictures to the project.",
];

const FIXED: &str = "the layers in here have fixed places, because this layout has no counterpart";

/// A part of the code, line by line.
pub(crate) type Part = Vec<String>;

/// Named colors, which all come from variables.
pub(crate) struct Names(Vec<(VariableId, String, Color)>);

impl Names {
    pub fn new(model: &Model) -> Self {
        let mut taken = vec![];
        let colors = model.variables.iter().filter_map(|(id, (name, value))| {
            let VariableValue::Color(color) = value else {
                return None;
            };
            Some((*id, unique(camel(name), &mut taken), *color))
        });
        Self(colors.collect())
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, Color)> {
        self.0
            .iter()
            .map(|(_, name, color)| (name.as_str(), *color))
    }

    /// `None` if the color has no name, or another value in this mode.
    pub fn find(&self, color: Color) -> Option<&str> {
        let (_, name, value) = self.0.iter().find(|(id, ..)| Some(*id) == color.variable)?;
        (value.to_bytes() == color.to_bytes()).then_some(name)
    }
}

impl Element {
    /// `None` if every child needs a fixed place.
    pub fn flow(&self) -> Option<&AutoLayout> {
        let layout = self.node.auto_layout()?;
        let is_simple = layout.grid.is_none() && layout.wrap.is_none();
        (is_simple && self.children().all(|child| child.in_flow)).then_some(layout)
    }

    /// `None` without any, and where the children have fixed places.
    pub fn padding(&self) -> Option<[f64; 4]> {
        let padding = self.flow()?.padding;
        (padding != [0.0; 4]).then_some(padding)
    }

    /// What gets lost here, as comments.
    pub fn comments(&self) -> Part {
        let mut notes = self.notes.clone();
        if self.node.auto_layout().is_some() && self.flow().is_none() {
            notes.push(FIXED);
        }
        if self
            .stroke()
            .is_some_and(|(stroke, _)| stroke.sides.is_some())
        {
            notes.push("the stroke is not on all sides, or not with the same width");
        }
        if self.node.blend.is_some() {
            notes.push("the blend mode is missing");
        }
        let notes = notes.into_iter();
        notes.map(|note| format!("// {note}")).collect()
    }

    /// The size in the code, with `Fill` only where the parent can do that.
    pub fn lengths(&self, parent: Option<&Self>) -> [Length; 2] {
        let size = self.shown_size();
        let is_free = parent.is_none_or(|parent| parent.flow().is_none());
        let lengths = [size.width, size.height];
        std::array::from_fn(|axis| match self.sizing[axis] {
            Sizing::Hug if self.flow().is_some() || matches!(self.content, Content::Text(_)) => {
                Length::Hug
            }
            Sizing::Fill if !is_free => Length::Fill,
            _ => Length::Fixed(lengths[axis]),
        })
    }

    pub fn shown_size(&self) -> Size {
        match &self.content {
            Content::Picture(_, area) => area.size(),
            _ => self.node.size,
        }
    }

    /// From the top left corner of the parent.
    pub fn place(&self) -> Point {
        let place = self.node.transform.position;
        match &self.content {
            Content::Picture(_, area) => place + area.origin().to_vec2(),
            _ => place,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Length {
    Hug,
    Fill,
    Fixed(f64),
}

pub(crate) fn families(element: &Element) -> BTreeSet<&str> {
    let mut found: BTreeSet<_> = element.children().flat_map(families).collect();
    if let Content::Text(content) = &element.content {
        found.insert(&content.family);
    }
    found
}

/// A text in double quotes. The names for values in a text start with a dollar sign, except in
/// Swift, where they need a backslash.
pub(crate) fn string(text: &str) -> String {
    let letters = text.chars().filter_map(|letter| match letter {
        '\n' => Some("\\n".to_owned()),
        '"' | '\\' => Some(format!("\\{letter}")),
        _ if letter.is_control() => None,
        _ => Some(letter.to_string()),
    });
    format!("\"{}\"", letters.collect::<String>())
}

pub(crate) fn string_with_dollar(text: &str) -> String {
    string(text).replace('$', "\\$")
}

/// The start and the end of a gradient, as shares of the size.
pub(crate) fn ends(gradient: &Gradient, size: Size) -> [Point; 2] {
    let to_layer = gradient.to_layer(size);
    let share = |point: Point| {
        Point::new(
            point.x / size.width.max(1e-9),
            point.y / size.height.max(1e-9),
        )
    };
    [Point::ZERO, Point::new(1.0, 0.0)].map(|point| share(to_layer * point))
}

/// The colors with the opacity of the fill.
pub(crate) fn stops(gradient: &Gradient, fill: &Fill) -> Vec<(f64, Color)> {
    let stops = gradient.stops.iter().map(|stop| {
        let alpha = stop.color.alpha * fill.opacity as f32;
        let color = Color {
            alpha,
            ..stop.color
        };
        (stop.offset, color)
    });
    stops.collect()
}

/// Compose and Flutter write a color without a name in the same way.
pub(crate) fn hex_color(color: Color) -> String {
    let [red, green, blue, alpha] = color.to_bytes();
    format!("Color(0x{alpha:02X}{red:02X}{green:02X}{blue:02X})")
}

pub(crate) fn line(text: impl Into<String>) -> Part {
    vec![text.into()]
}

pub(crate) fn indent(part: Part) -> impl Iterator<Item = String> {
    part.into_iter().map(|line| match line.is_empty() {
        true => line,
        false => format!("  {line}"),
    })
}

/// `name(`, the arguments, and `)`. Short ones stay on one line.
pub(crate) fn call(name: &str, arguments: Vec<Part>) -> Part {
    let is_short = arguments.iter().all(|part| part.len() == 1);
    let length: usize = arguments.iter().flatten().map(|line| line.len() + 2).sum();
    if is_short && name.len() + length < 80 {
        return line(format!("{name}({})", arguments.concat().join(", ")));
    }
    let mut part = line(format!("{name}("));
    for mut argument in arguments {
        if let Some(last) = argument.last_mut() {
            last.push(',');
        }
        part.extend(indent(argument));
    }
    part.push(")".to_owned());
    part
}

/// `name: value`
pub(crate) fn named(name: &str, between: &str, mut value: Part) -> Part {
    // Comments stay in front of the name.
    let first = value.iter_mut().find(|line| !line.starts_with("//"));
    if let Some(first) = first {
        *first = format!("{name}{between}{first}");
    }
    value
}
