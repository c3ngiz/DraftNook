//! Flutter 3.27 and later. Pictures need the package `flutter_svg`.

use draftnook_doc::kurbo::Size;
use draftnook_doc::{
    Align, Color, Direction, EffectKind, Fill, Gap, GradientKind, NodeKind, StrokePosition,
    TextAlign, TextContent,
};
use draftnook_text::shown_text;

use super::model::{Content, Element, Model};
use super::native::{self, Length, Names, Part, call, indent, line, named, string_with_dollar};
use super::{number, pascal};

pub(crate) fn flutter(model: &Model) -> String {
    let writer = Writer {
        model,
        names: Names::new(model),
    };
    let name = pascal(&model.root.node.name);
    let mut lines: Part = native::NOTICE.map(str::to_owned).into();
    lines.push(String::new());
    lines.push("import 'dart:math';".to_owned());
    lines.push("import 'dart:ui';".to_owned());
    lines.push(String::new());
    lines.push("import 'package:flutter/material.dart';".to_owned());
    if !model.pictures.is_empty() {
        lines.push("import 'package:flutter_svg/flutter_svg.dart';".to_owned());
    }
    lines.push(String::new());
    for (name, color) in writer.names.iter() {
        lines.push(format!("const {name} = {};", plain_color(color)));
    }
    if writer.names.iter().next().is_some() {
        lines.push(String::new());
    }
    let mut value = named("return", " ", writer.element(&model.root, None));
    if let Some(last) = value.last_mut() {
        last.push(';');
    }
    let mut build = line("@override");
    build.push("Widget build(BuildContext context) {".to_owned());
    build.extend(indent(value));
    build.push("}".to_owned());
    // Other widgets have names like "Row", too.
    lines.push(format!("class {name}View extends StatelessWidget {{"));
    lines.push(format!("  const {name}View({{super.key}});"));
    lines.push(String::new());
    lines.extend(indent(build));
    lines.push("}\n".to_owned());
    lines.join("\n")
}

struct Writer<'a> {
    model: &'a Model,
    names: Names,
}

impl Writer<'_> {
    fn element(&self, this: &Element, parent: Option<&Element>) -> Part {
        let mut widget = match &this.content {
            Content::Picture(index, _) => {
                let name = &self.model.pictures[*index].0;
                let size = this.shown_size();
                let arguments = [
                    format!("'assets/{name}'"),
                    format!("width: {}", number(size.width)),
                    format!("height: {}", number(size.height)),
                ];
                call("SvgPicture.asset", arguments.map(line).into())
            }
            Content::Text(content) => {
                let text = self.text(this, content);
                let sizes = sizes(this, parent);
                match sizes.is_empty() {
                    true => text,
                    false => with_child("SizedBox", sizes, text),
                }
            }
            Content::Children(_) => self.container(this, parent),
        };
        if !matches!(this.content, Content::Picture(..)) {
            widget = changed(this, widget);
        }
        let notes = this
            .all_notes()
            .into_iter()
            .map(|note| format!("// {note}"));
        let flow = parent.and_then(Element::flow);
        if let Some(parent) = parent.filter(|_| flow.is_none()) {
            debug_assert!(parent.flow().is_none());
            let place = this.place();
            let place = [
                format!("left: {}", number(place.x)),
                format!("top: {}", number(place.y)),
            ];
            widget = with_child("Positioned", place.map(line).into(), widget);
        }
        if let Some(layout) = flow {
            let [width, height] = this.lengths(parent);
            let along = match layout.direction {
                Direction::Row => width,
                Direction::Column => height,
            };
            if along == Length::Fill {
                widget = with_child("Expanded", vec![], widget);
            }
        }
        notes.chain(widget).collect()
    }

    fn container(&self, this: &Element, parent: Option<&Element>) -> Part {
        let node = &this.node;
        let mut arguments = sizes(this, parent);
        let flow = this.flow();
        if let Some(layout) = flow.filter(|layout| layout.padding != [0.0; 4]) {
            let [top, right, bottom, left] = layout.padding.map(number);
            let padding = format!("EdgeInsets.fromLTRB({left}, {top}, {right}, {bottom})");
            arguments.push(line(format!("padding: {padding}")));
        }
        let decoration = self.decoration(this);
        if !decoration.is_empty() {
            let decoration = call("BoxDecoration", decoration);
            let clips = matches!(node.kind, NodeKind::Frame { clip: true });
            if clips && this.children().next().is_some() {
                arguments.push(line("clipBehavior: Clip.antiAlias"));
            }
            arguments.push(named("decoration", ": ", decoration));
        }
        if this.children().next().is_none() {
            return call("Container", arguments);
        }
        let mut children = line("[");
        for child in this.children() {
            let mut child = self.element(child, Some(this));
            if let Some(last) = child.last_mut() {
                last.push(',');
            }
            children.extend(indent(child));
        }
        children.push("]".to_owned());
        let children = named("children", ": ", children);
        let child = match flow {
            None => call("Stack", vec![line("clipBehavior: Clip.none"), children]),
            Some(layout) => {
                let align = layout.align;
                let (name, along, across, axis) = match layout.direction {
                    Direction::Row => ("Row", align.horizontal, align.vertical, 0),
                    Direction::Column => ("Column", align.vertical, align.horizontal, 1),
                };
                let word = |align| match align {
                    Align::Start => "start",
                    Align::Center => "center",
                    Align::End => "end",
                };
                let mut arguments = vec![];
                if this.lengths(parent)[axis] == Length::Hug {
                    arguments.push(line("mainAxisSize: MainAxisSize.min"));
                }
                let (along, gap) = match layout.gap {
                    Gap::Auto => ("spaceBetween", 0.0),
                    Gap::Fixed(gap) => (word(along), gap),
                };
                arguments.push(line(format!(
                    "mainAxisAlignment: MainAxisAlignment.{along}"
                )));
                let across = word(across);
                arguments.push(line(format!(
                    "crossAxisAlignment: CrossAxisAlignment.{across}"
                )));
                if gap != 0.0 {
                    arguments.push(line(format!("spacing: {}", number(gap))));
                }
                arguments.push(children);
                call(name, arguments)
            }
        };
        if arguments.is_empty() {
            return child;
        }
        with_child("Container", arguments, child)
    }

    fn decoration(&self, this: &Element) -> Vec<Part> {
        let node = &this.node;
        let mut parts = vec![];
        let fills: Vec<_> = this.fills().rev().collect();
        // A decoration has one color, and a gradient on top of it hides the color.
        if let Some(fill) = fills.first() {
            if fills.len() > 1 {
                parts.push(vec![
                    "// there are more fills behind this one".to_owned(),
                    self.fill(fill, node.size),
                ]);
            } else {
                parts.push(line(self.fill(fill, node.size)));
            }
        }
        if node.kind == NodeKind::FULL_ELLIPSE {
            let half = |length: f64| number(length / 2.0);
            let (x, y) = (half(node.size.width), half(node.size.height));
            let radius = format!("BorderRadius.all(Radius.elliptical({x}, {y}))");
            parts.push(line(format!("borderRadius: {radius}")));
        } else if node.corner_radii != [0.0; 4] {
            let radii = node.corner_radii;
            let radius = match radii == [radii[0]; 4] {
                true => format!("circular({})", number(radii[0])),
                false => {
                    let names = ["topLeft", "topRight", "bottomRight", "bottomLeft"];
                    let radii = names.iter().zip(radii);
                    let radii = radii.map(|(name, radius)| {
                        format!("{name}: Radius.circular({})", number(radius))
                    });
                    format!("only({})", radii.collect::<Vec<_>>().join(", "))
                }
            };
            parts.push(line(format!("borderRadius: BorderRadius.{radius}")));
        }
        if let Some((stroke, color)) = this.stroke() {
            let width = number(stroke.even_width().unwrap_or(stroke.width));
            let mut arguments = vec![
                line(format!("color: {}", self.color(color, stroke.fill.opacity))),
                line(format!("width: {width}")),
            ];
            let align = match stroke.position {
                StrokePosition::Inside => None,
                StrokePosition::Center => Some("Center"),
                StrokePosition::Outside => Some("Outside"),
            };
            if let Some(align) = align {
                arguments.push(line(format!("strokeAlign: BorderSide.strokeAlign{align}")));
            }
            parts.push(named("border", ": ", call("Border.all", arguments)));
        }
        let mut shadows = vec![];
        for effect in this.effects() {
            match effect.kind {
                EffectKind::DropShadow(shadow) => {
                    let (x, y) = (number(shadow.offset.x), number(shadow.offset.y));
                    let mut arguments = vec![
                        line(format!("color: {}", self.color(shadow.color, 1.0))),
                        line(format!("offset: Offset({x}, {y})")),
                        line(format!("blurRadius: {}", number(shadow.blur))),
                    ];
                    if shadow.spread != 0.0 {
                        arguments.push(line(format!("spreadRadius: {}", number(shadow.spread))));
                    }
                    shadows.extend(call("BoxShadow", arguments));
                    if let Some(last) = shadows.last_mut() {
                        last.push(',');
                    }
                }
                EffectKind::InnerShadow(_) => {
                    shadows.push("// the inner shadow is missing".to_owned());
                }
                // They are around the container.
                EffectKind::LayerBlur(_) | EffectKind::BackgroundBlur(_) | EffectKind::Glass(_) => {
                }
                EffectKind::Noise(_) | EffectKind::Texture(_) => {}
            }
        }
        if !shadows.is_empty() {
            let mut list = line("boxShadow: [");
            list.extend(indent(shadows));
            list.push("]".to_owned());
            parts.push(list);
        }
        parts
    }

    fn text(&self, this: &Element, content: &TextContent) -> Part {
        let text = string_with_dollar(&shown_text(&content.text, content.case));
        let mut arguments = vec![line(text)];
        let align = match content.align {
            TextAlign::Left => None,
            TextAlign::Center => Some("center"),
            TextAlign::Right => Some("right"),
            TextAlign::Justified => Some("justify"),
        };
        if let Some(align) = align {
            arguments.push(line(format!("textAlign: TextAlign.{align}")));
        }
        if let Some(lines) = content.max_lines {
            arguments.push(line(format!("maxLines: {lines}")));
            arguments.push(line("overflow: TextOverflow.ellipsis"));
        }
        let mut style = vec![];
        if let Some(fill) = this.fills().next_back() {
            let color = match (fill.color(), fill.gradient()) {
                (Some(color), _) => line(format!("color: {}", self.color(color, fill.opacity))),
                (None, gradient) => {
                    let first = gradient.and_then(|gradient| gradient.stops.first());
                    let color = first.map_or(Color::hex(0), |stop| stop.color);
                    vec![
                        "// the gradient is missing".to_owned(),
                        format!("color: {}", self.color(color, fill.opacity)),
                    ]
                }
            };
            style.push(color);
        }
        let family = string_with_dollar(&content.family);
        style.push(line(format!("fontFamily: {family}")));
        style.push(line(format!("fontSize: {}", number(content.size))));
        let weight = (content.weight.clamp(100, 900) + 50) / 100 * 100;
        style.push(line(format!("fontWeight: FontWeight.w{weight}")));
        if content.italic {
            style.push(line("fontStyle: FontStyle.italic"));
        }
        if content.letter_spacing != 0.0 {
            let spacing = number(content.letter_spacing * content.size / 100.0);
            style.push(line(format!("letterSpacing: {spacing}")));
        }
        let decoration = match (content.underline, content.strikethrough) {
            (false, false) => None,
            (true, false) => Some("underline"),
            (false, true) => Some("lineThrough"),
            (true, true) => Some("combine([TextDecoration.underline, TextDecoration.lineThrough])"),
        };
        if let Some(decoration) = decoration {
            style.push(line(format!("decoration: TextDecoration.{decoration}")));
        }
        // Flutter counts in font sizes.
        let height = content
            .line_height
            .map_or(1.2, |height| height / content.size);
        style.push(line(format!("height: {}", number(height))));
        arguments.push(named("style", ": ", call("TextStyle", style)));
        call("Text", arguments)
    }

    /// `color: …` or `gradient: …`
    fn fill(&self, fill: &Fill, size: Size) -> String {
        let Some(gradient) = fill.gradient() else {
            let color = fill.color().unwrap_or(Color::hex(0));
            return format!("color: {}", self.color(color, fill.opacity));
        };
        let stops = native::stops(gradient, fill);
        let colors: Vec<_> = stops
            .iter()
            .map(|(_, color)| self.color(*color, 1.0))
            .collect();
        let offsets: Vec<_> = stops.iter().map(|(offset, _)| number(*offset)).collect();
        let stops = format!(
            "colors: [{}], stops: [{}]",
            colors.join(", "),
            offsets.join(", ")
        );
        let ends = native::ends(gradient, size);
        let across = ends[1] - ends[0];
        // From -1 on the left to 1 on the right.
        let [start, end] = ends.map(|end| {
            let (x, y) = (number(end.x * 2.0 - 1.0), number(end.y * 2.0 - 1.0));
            format!("Alignment({x}, {y})")
        });
        let across = (across.x * size.width, across.y * size.height);
        match gradient.kind {
            GradientKind::Linear => {
                format!("gradient: LinearGradient(begin: {start}, end: {end}, {stops})")
            }
            GradientKind::Radial | GradientKind::Diamond => {
                // As a share of the shorter side.
                let radius = across.0.hypot(across.1) / size.width.min(size.height).max(1e-9);
                let radius = number(radius);
                format!("gradient: RadialGradient(center: {start}, radius: {radius}, {stops})")
            }
            GradientKind::Angular => {
                let angle = number(across.1.atan2(across.0));
                let turn = format!("transform: GradientRotation({angle})");
                format!("gradient: SweepGradient(center: {start}, {turn}, {stops})")
            }
        }
    }

    fn color(&self, color: Color, opacity: f64) -> String {
        match self.names.find(color) {
            Some(name) if opacity < 1.0 => {
                format!("{name}.withValues(alpha: {})", number(opacity))
            }
            Some(name) => name.to_owned(),
            None => plain_color(color.with_alpha(color.alpha * opacity as f32)),
        }
    }
}

/// Everything in Flutter that is a widget around another one.
fn changed(this: &Element, mut widget: Part) -> Part {
    let node = &this.node;
    for effect in this.effects() {
        let blur = |blur: f64| {
            let sigma = number(blur / 2.0);
            let filter = format!("ImageFilter.blur(sigmaX: {sigma}, sigmaY: {sigma})");
            vec![line(format!("filter: {filter}"))]
        };
        match effect.kind {
            EffectKind::LayerBlur(layer) => {
                widget = with_child("ImageFiltered", blur(layer.blur), widget);
            }
            EffectKind::BackgroundBlur(behind) => {
                widget = with_child("BackdropFilter", blur(behind.blur), widget);
                widget = with_child("ClipRect", vec![], widget);
            }
            EffectKind::Glass(glass) => {
                widget = with_child("BackdropFilter", blur(glass.blur.blur), widget);
                widget = with_child("ClipRect", vec![], widget);
            }
            EffectKind::DropShadow(_)
            | EffectKind::InnerShadow(_)
            | EffectKind::Noise(_)
            | EffectKind::Texture(_) => {}
        }
    }
    if node.opacity < 1.0 {
        let opacity = line(format!("opacity: {}", number(node.opacity)));
        widget = with_child("Opacity", vec![opacity], widget);
    }
    let turn = node.transform;
    if turn.flip_x || turn.flip_y {
        let flips = [
            line(format!("flipX: {}", turn.flip_x)),
            line(format!("flipY: {}", turn.flip_y)),
        ];
        widget = with_child("Transform.flip", flips.into(), widget);
    }
    if turn.rotation != 0.0 {
        let angle = line(format!("angle: {} * pi / 180", number(turn.rotation)));
        widget = with_child("Transform.rotate", vec![angle], widget);
    }
    widget
}

fn sizes(this: &Element, parent: Option<&Element>) -> Vec<Part> {
    let flow = parent
        .and_then(Element::flow)
        .map(|layout| layout.direction);
    let names = [("width", Direction::Row), ("height", Direction::Column)];
    let sizes = names.into_iter().zip(this.lengths(parent));
    let sizes = sizes.filter_map(|((name, along), length)| match length {
        Length::Hug => None,
        // `Expanded` does that.
        Length::Fill if flow == Some(along) => None,
        Length::Fill => Some(line(format!("{name}: double.infinity"))),
        Length::Fixed(length) => Some(line(format!("{name}: {}", number(length)))),
    });
    sizes.collect()
}

fn with_child(name: &str, mut arguments: Vec<Part>, child: Part) -> Part {
    arguments.push(named("child", ": ", child));
    call(name, arguments)
}

fn plain_color(color: Color) -> String {
    let [red, green, blue, alpha] = color.to_bytes();
    format!("Color(0x{alpha:02X}{red:02X}{green:02X}{blue:02X})")
}
