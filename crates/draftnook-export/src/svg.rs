//! SVG files. They are text, so we write them ourselves.

use std::fmt::{Display, Formatter, Result, Write};

use base64::Engine;
use base64::prelude::BASE64_STANDARD as BASE64;
use draftnook_doc::kurbo::{Affine, BezPath, PathEl, Point, Rect};
use draftnook_doc::{BlendMode, Color, FillRule, ImageFormat, LineCap, LineJoin, MaskMode};
use draftnook_scene::Scene;

use crate::drawing::{
    Abilities, Drawing, Group, Ink, Line, Mask, Part, Shape, Simple, Text, drawing,
};
use crate::fallback::Picture;
use crate::{ExportError, Exported};

/// Everything in the scene. The scale only changes the size at which it is shown at first.
/// With `text`, letters stay text instead of becoming shapes.
pub fn svg(scene: &Scene, scale: f64, text: bool) -> std::result::Result<Exported, ExportError> {
    let can = Abilities {
        letters: &|_| text,
        emoji: true,
        blurs: true,
    };
    let Drawing { size, parts, notes } = drawing(scene, can).ok_or(ExportError::Empty)?;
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
                Part::Picture(picture) => {
                    let element = image(picture);
                    self.line(depth, &element);
                }
                Part::Text(text) => {
                    let element = self.text(text, "");
                    self.line(depth, &element);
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
            [Part::Text(text)] if group.clip.is_empty() && group.mask.is_none() => {
                let element = self.text(text, &attributes);
                self.line(depth, &element);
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
        if let Some(blur) = &group.blur {
            let id = self.new_id("blur");
            // Otherwise, colors are mixed in another way than everywhere else.
            self.definitions += &format!(
                "    <filter id=\"{id}\" filterUnits=\"userSpaceOnUse\" {} \
                 color-interpolation-filters=\"sRGB\">\
                 <feGaussianBlur stdDeviation=\"{}\"/></filter>\n",
                place(blur.area),
                Number(blur.deviation)
            );
            text += &format!(" filter=\"url(#{id})\"");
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
        if let Some(line) = &shape.line {
            text += &self.ink("stroke", &shape.ink, Affine::IDENTITY);
            text += &line_attributes(line);
        } else {
            text += &self.ink("fill", &shape.ink, Affine::IDENTITY);
            if shape.fill_rule == FillRule::EvenOdd {
                text += " fill-rule=\"evenodd\"";
            }
        }
        text + &blend(shape.blend)
    }

    /// `attribute` is "fill" or "stroke". `place` leads from the element to the file.
    fn ink(&mut self, attribute: &str, ink: &Ink, place: Affine) -> String {
        let ramp = match ink {
            Ink::Solid(color) => return painted(attribute, attribute, *color),
            Ink::Gradient(ramp) => ramp,
        };
        let id = self.new_id("gradient");
        let (kind, line) = match ramp.is_radial {
            true => ("radialGradient", "cx=\"0\" cy=\"0\" r=\"1\""),
            false => ("linearGradient", "x1=\"0\" y1=\"0\" x2=\"1\" y2=\"0\""),
        };
        let stops = ramp.stops.iter().map(|stop| {
            let color = painted("stop-color", "stop", stop.color);
            format!("<stop offset=\"{}\"{color}/>", Number(stop.offset))
        });
        let stops: String = stops.collect();
        let place = matrix(place.inverse() * ramp.place);
        self.definitions += &format!(
            "    <{kind} id=\"{id}\" gradientUnits=\"userSpaceOnUse\" {line} \
             gradientTransform=\"{place}\">{stops}</{kind}>\n"
        );
        format!(" {attribute}=\"url(#{id})\"")
    }

    /// Every line starts at its place on the canvas. Inside of it, the program that shows the
    /// file decides.
    fn text(&mut self, text: &Text, attributes: &str) -> String {
        let ink = self.ink("fill", &text.ink, text.place);
        let mut lines = String::new();
        for run in &text.layout.runs {
            let Some(first) = run.glyphs.first() else {
                continue;
            };
            let [x, y] = [first.origin.x, first.origin.y].map(Number);
            let (family, size) = (Escaped(&run.family), Number(run.size));
            let mut style = String::new();
            if run.italic {
                style += " font-style=\"italic\"";
            }
            if run.letter_spacing != 0.0 {
                style += &format!(" letter-spacing=\"{}\"", Number(run.letter_spacing));
            }
            lines += &format!(
                "<tspan x=\"{x}\" y=\"{y}\" font-family=\"'{family}', sans-serif\" font-size=\"{size}\" \
                 font-weight=\"{}\"{style}>{}</tspan>",
                run.font.weight,
                Escaped(&run.text)
            );
        }
        let place = matrix(text.place);
        format!(
            "<text transform=\"{place}\" xml:space=\"preserve\"{ink}{attributes}>{lines}</text>"
        )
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

/// A color and its alpha, which have attributes of their own.
fn painted(attribute: &str, prefix: &str, color: Color) -> String {
    let [red, green, blue, _] = color.to_bytes();
    let mut text = format!(" {attribute}=\"#{red:02X}{green:02X}{blue:02X}\"");
    if color.alpha < 1.0 {
        text += &format!(" {prefix}-opacity=\"{}\"", Number(color.alpha.into()));
    }
    text
}

fn image(picture: &Picture) -> String {
    let kind = match picture.format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::WebP => "webp",
    };
    let [width, height] = [picture.size.width, picture.size.height].map(Number);
    let place = matrix(picture.place);
    let data = BASE64.encode(&picture.bytes);
    format!(
        "<image width=\"{width}\" height=\"{height}\" transform=\"{place}\" \
         href=\"data:image/{kind};base64,{data}\"/>"
    )
}

fn matrix(transform: Affine) -> String {
    // Three decimals are not enough here, because these are multiplied with large numbers.
    let numbers = transform.as_coeffs().map(|number| {
        let rounded = (number * 1e6).round() / 1e6 + 0.0;
        rounded.to_string()
    });
    format!("matrix({})", numbers.join(" "))
}

fn blend(mode: BlendMode) -> String {
    let name = match mode {
        // Never appears here, because only few formats know them.
        BlendMode::LinearBurn | BlendMode::LinearDodge => return String::new(),
        BlendMode::Normal => return String::new(),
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
