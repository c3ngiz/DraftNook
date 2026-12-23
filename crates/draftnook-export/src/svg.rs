//! SVG files. They are text, so we write them ourselves.

use std::fmt::{Display, Formatter, Result, Write};

use draftnook_doc::kurbo::{BezPath, PathEl, Point, Rect};
use draftnook_doc::{BlendMode, Color, FillRule, LineCap, LineJoin, MaskMode};
use draftnook_scene::Scene;

use crate::drawing::{Drawing, Group, Line, Mask, Part, Shape, Simple, drawing};
use crate::{ExportError, Exported};

/// Everything in the scene. The scale only changes the size at which it is shown at first.
pub fn svg(scene: &Scene, scale: f64) -> std::result::Result<Exported, ExportError> {
    let Drawing { size, parts, notes } = drawing(scene).ok_or(ExportError::Empty)?;
    let mut writer = Writer::default();
    writer.parts(&parts, 1);
    let (width, height) = (Number(size.width), Number(size.height));
    let (shown_width, shown_height) = (Number(size.width * scale), Number(size.height * scale));
    let mut text = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{shown_width}\" \
         height=\"{shown_height}\" viewBox=\"0 0 {width} {height}\" fill=\"none\">\n"
    );
    if !writer.definitions.is_empty() {
        text += &format!("  <defs>\n{}  </defs>\n", writer.definitions);
    }
    text += &writer.body;
    text += "</svg>\n";
    Ok(Exported {
        bytes: text.into_bytes(),
        notes,
    })
}

/// With at most three decimals. More cannot be seen and makes the file large.
#[derive(Clone, Copy)]
struct Number(f64);

impl Display for Number {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        // Adding 0 turns -0 into 0.
        write!(f, "{}", (self.0 * 1000.0).round() / 1000.0 + 0.0)
    }
}

/// Text from the document. Characters with a meaning in SVG would otherwise become part of
/// the structure of the file, for example in a layer with the name `<b>`.
struct Escaped<'a>(&'a str);

impl Display for Escaped<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        for character in self.0.chars() {
            match character {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                '"' => f.write_str("&quot;")?,
                // XML does not allow these at all.
                '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
                '\u{fffe}' | '\u{ffff}' => {}
                character => f.write_char(character)?,
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Writer {
    body: String,
    /// What other elements refer to.
    definitions: String,
    count: usize,
    /// The names that are taken.
    ids: std::collections::BTreeSet<String>,
}

impl Writer {
    fn line(&mut self, depth: usize, text: &str) {
        self.body += &"  ".repeat(depth);
        self.body += text;
        self.body.push('\n');
    }

    fn parts(&mut self, parts: &[Part], depth: usize) {
        for part in parts {
            match part {
                Part::Group(group) => self.group(group, depth),
                Part::Shape(shape) => {
                    let element = self.shape(shape);
                    self.line(depth, &format!("<{element}/>"));
                }
            }
        }
    }

    fn group(&mut self, group: &Group, depth: usize) {
        let attributes = self.group_attributes(group);
        match &group.parts[..] {
            // Without a group around it, the file is easier to read.
            [Part::Shape(shape)] if shape.blend.is_normal() => {
                let element = self.shape(shape);
                self.line(depth, &format!("<{element}{attributes}/>"));
            }
            parts if attributes.is_empty() => self.parts(parts, depth),
            parts => {
                self.line(depth, &format!("<g{attributes}>"));
                self.parts(parts, depth + 1);
                self.line(depth, "</g>");
            }
        }
    }

    fn group_attributes(&mut self, group: &Group) -> String {
        let mut text = String::new();
        if !group.name.is_empty() {
            let id = self.id(&group.name);
            text += &format!(" id=\"{}\"", Escaped(&id));
        }
        if group.opacity < 1.0 {
            text += &format!(" opacity=\"{}\"", Number(group.opacity));
        }
        match group.blend {
            Some(BlendMode::Normal) if group.parts.len() > 1 => {
                text += " style=\"isolation:isolate\"";
            }
            Some(mode) => text += &blend(mode),
            None => {}
        }
        if !group.clip.is_empty() {
            let id = self.new_id("clip");
            let shapes = group.clip.iter().map(|(path, rule)| {
                let rule = match rule {
                    FillRule::NonZero => "",
                    FillRule::EvenOdd => " clip-rule=\"evenodd\"",
                };
                format!("<path d=\"{}\"{rule}/>", Data(path))
            });
            let shapes: String = shapes.collect();
            self.definitions += &format!("    <clipPath id=\"{id}\">{shapes}</clipPath>\n");
            text += &format!(" clip-path=\"url(#{id})\"");
        }
        if let Some(mask) = &group.mask {
            let id = self.mask(mask);
            text += &format!(" mask=\"url(#{id})\"");
        }
        text
    }

    fn mask(&mut self, mask: &Mask) -> String {
        let id = self.new_id("mask");
        // Its content is written like everything else, and then moved to the definitions.
        let body = std::mem::take(&mut self.body);
        self.parts(&mask.parts, 3);
        let content = std::mem::replace(&mut self.body, body);
        let kind = match mask.mode {
            MaskMode::Brightness => "luminance",
            MaskMode::Alpha | MaskMode::Outline => "alpha",
        };
        self.definitions += &format!(
            "    <mask id=\"{id}\" maskUnits=\"userSpaceOnUse\" {} style=\"mask-type:{kind}\">\n\
             {content}    </mask>\n",
            place(mask.area)
        );
        id
    }

    /// The element without its brackets.
    fn shape(&mut self, shape: &Shape) -> String {
        let mut text = match shape.simple {
            Some(Simple::Rectangle { rect, radius }) => {
                let radius = match radius > 0.0 {
                    true => format!(" rx=\"{}\"", Number(radius)),
                    false => String::new(),
                };
                format!("rect {}{radius}", place(rect))
            }
            Some(Simple::Ellipse(rect)) => {
                let (center, size) = (rect.center(), rect.size() / 2.0);
                let [x, y, rx, ry] = [center.x, center.y, size.width, size.height].map(Number);
                format!("ellipse cx=\"{x}\" cy=\"{y}\" rx=\"{rx}\" ry=\"{ry}\"")
            }
            None => format!("path d=\"{}\"", Data(&shape.path)),
        };
        let color = paint(shape.color);
        match &shape.line {
            Some(line) => text += &format!(" stroke={color}{}", line_attributes(line)),
            None => text += &format!(" fill={color}"),
        }
        if shape.fill_rule == FillRule::EvenOdd && shape.line.is_none() {
            text += " fill-rule=\"evenodd\"";
        }
        if shape.color.alpha < 1.0 {
            let name = if shape.line.is_some() {
                "stroke"
            } else {
                "fill"
            };
            text += &format!(" {name}-opacity=\"{}\"", Number(shape.color.alpha.into()));
        }
        text + &blend(shape.blend)
    }

    /// Two layers can have the same name, but not the same ID.
    fn id(&mut self, name: &str) -> String {
        let name: String = name.split_whitespace().collect::<Vec<_>>().join("-");
        let mut id = name.clone();
        let mut number = 1;
        while !self.ids.insert(id.clone()) {
            number += 1;
            id = format!("{name}-{number}");
        }
        id
    }

    fn new_id(&mut self, kind: &str) -> String {
        self.count += 1;
        let name = format!("{kind}-{}", self.count);
        self.id(&name)
    }
}

fn line_attributes(line: &Line) -> String {
    let mut text = format!(" stroke-width=\"{}\"", Number(line.width));
    match line.cap {
        LineCap::Butt => {}
        LineCap::Round => text += " stroke-linecap=\"round\"",
        LineCap::Square => text += " stroke-linecap=\"square\"",
    }
    match line.join {
        LineJoin::Miter => {}
        LineJoin::Round => text += " stroke-linejoin=\"round\"",
        LineJoin::Bevel => text += " stroke-linejoin=\"bevel\"",
    }
    if let Some([length, gap]) = line.dashes {
        let (length, gap) = (Number(length), Number(gap));
        text += &format!(" stroke-dasharray=\"{length} {gap}\"");
    }
    text
}

fn place(rect: Rect) -> String {
    let [x, y] = [rect.x0, rect.y0].map(Number);
    let [width, height] = [rect.width(), rect.height()].map(Number);
    format!("x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\"")
}

/// Without its alpha.
fn paint(color: Color) -> String {
    let [red, green, blue, _] = color.to_bytes();
    format!("\"#{red:02X}{green:02X}{blue:02X}\"")
}

/// shortcut: modes that CSS does not know are left out. Draw them as a picture.
fn blend(mode: BlendMode) -> String {
    let name = match mode {
        BlendMode::Normal | BlendMode::LinearBurn | BlendMode::LinearDodge => return String::new(),
        BlendMode::Darken => "darken",
        BlendMode::Multiply => "multiply",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::Lighten => "lighten",
        BlendMode::Screen => "screen",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::Overlay => "overlay",
        BlendMode::SoftLight => "soft-light",
        BlendMode::HardLight => "hard-light",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
    };
    format!(" style=\"mix-blend-mode:{name}\"")
}

/// A path in the form of the attribute `d`.
struct Data<'a>(&'a BezPath);

impl Display for Data<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        let point = |point: Point| format!("{} {}", Number(point.x), Number(point.y));
        for element in self.0.elements() {
            match *element {
                PathEl::MoveTo(to) => write!(f, "M{}", point(to))?,
                PathEl::LineTo(to) => write!(f, "L{}", point(to))?,
                PathEl::QuadTo(control, to) => write!(f, "Q{} {}", point(control), point(to))?,
                PathEl::CurveTo(first, second, to) => {
                    write!(f, "C{} {} {}", point(first), point(second), point(to))?;
                }
                PathEl::ClosePath => f.write_char('Z')?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        for (number, text) in [
            (1.0, "1"),
            (0.12345, "0.123"),
            (-0.0001, "0"),
            (1e6, "1000000"),
        ] {
            assert_eq!(Number(number).to_string(), text);
        }
    }

    #[test]
    fn names_cannot_change_the_structure() {
        let name = "<b> \"A & B\"\u{1}</b>";
        let text = Escaped(name).to_string();
        assert_eq!(text, "&lt;b&gt; &quot;A &amp; B&quot;&lt;/b&gt;");
        let mut writer = Writer::default();
        assert_eq!(writer.id("My icon"), "My-icon");
        assert_eq!(writer.id("My icon"), "My-icon-2");
    }
}
