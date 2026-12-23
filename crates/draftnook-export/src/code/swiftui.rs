//! SwiftUI for iOS 17 and later.

use draftnook_doc::kurbo::Size;
use draftnook_doc::{
    Align, Alignment, Color, Direction, EffectKind, Fill, Gap, GradientKind, NodeKind,
    StrokePosition, TextAlign, TextContent, TextSizing,
};

use draftnook_text::shown_text;

use super::model::{Content, Element, Model};
use super::native::{self, Length, Names, Part, indent, line};
use super::{number, pascal};

pub(crate) fn swiftui(model: &Model) -> String {
    let writer = Writer {
        model,
        names: Names::new(model),
    };
    let mut lines: Part = native::NOTICE.map(str::to_owned).into();
    lines.extend(["".to_owned(), "import SwiftUI".to_owned()]);
    if writer.names.iter().next().is_some() {
        lines.extend(["".to_owned(), "extension Color {".to_owned()]);
        for (name, color) in writer.names.iter() {
            lines.push(format!("  static let {name} = {}", plain_color(color)));
        }
        lines.push("}".to_owned());
    }
    lines.push(String::new());
    let mut body = line("var body: some View {");
    body.extend(indent(writer.element(&model.root, None)));
    body.push("}".to_owned());
    lines.push(format!(
        "struct {}View: View {{",
        pascal(&model.root.node.name)
    ));
    lines.extend(indent(body));
    lines.push("}\n".to_owned());
    lines.join("\n")
}

struct Writer<'a> {
    model: &'a Model,
    names: Names,
}

impl Writer<'_> {
    fn element(&self, this: &Element, parent: Option<&Element>) -> Part {
        let notes = this.all_notes().into_iter();
        let mut part: Part = notes.map(|note| format!("// {note}")).collect();
        part.extend(match &this.content {
            Content::Picture(index, _) => {
                let name = self.model.pictures[*index].0.trim_end_matches(".svg");
                vec![format!("Image(\"{name}\")"), "  .resizable()".to_owned()]
            }
            Content::Text(content) => self.text(this, content),
            Content::Children(_) => self.children(this),
        });
        let changes = self.changes(this, parent).into_iter();
        // Behind a bracket, they start where it stands.
        let start = if part.last().is_some_and(|line| line == "}") {
            ""
        } else {
            "  "
        };
        part.extend(changes.map(|change| format!("{start}{change}")));
        part
    }

    fn children(&self, this: &Element) -> Part {
        let Some(layout) = this.flow() else {
            if this.children().next().is_none() {
                return line("Color.clear");
            }
            let mut part = line("ZStack(alignment: .topLeading) {");
            for child in this.children() {
                part.extend(indent(self.element(child, Some(this))));
            }
            part.push("}".to_owned());
            return part;
        };
        let align = layout.align;
        let (name, across) = match layout.direction {
            Direction::Row if align.baseline => ("HStack", ".firstTextBaseline"),
            Direction::Row => ("HStack", vertical(align.vertical)),
            Direction::Column => ("VStack", horizontal(align.horizontal)),
        };
        let gap = match layout.gap {
            Gap::Fixed(gap) => number(gap),
            Gap::Auto => "0".to_owned(),
        };
        let mut part = line(format!("{name}(alignment: {across}, spacing: {gap}) {{"));
        for (index, child) in this.children().enumerate() {
            if index > 0 && layout.gap == Gap::Auto {
                part.push("  Spacer(minLength: 0)".to_owned());
            }
            part.extend(indent(self.element(child, Some(this))));
        }
        part.push("}".to_owned());
        part
    }

    fn text(&self, this: &Element, content: &TextContent) -> Part {
        let text = native::string(&shown_text(&content.text, content.case));
        let family = native::string(&content.family);
        let size = number(content.size);
        let mut part = line(format!("Text(verbatim: {text})"));
        part.push(format!("  .font(.custom({family}, size: {size}))"));
        part.push(format!("  .fontWeight({})", weight(content.weight)));
        if content.italic {
            part.push("  .italic()".to_owned());
        }
        if content.underline {
            part.push("  .underline()".to_owned());
        }
        if content.strikethrough {
            part.push("  .strikethrough()".to_owned());
        }
        if content.letter_spacing != 0.0 {
            let spacing = number(content.letter_spacing * content.size / 100.0);
            part.push(format!("  .kerning({spacing})"));
        }
        if let Some(height) = content.line_height {
            // Swift wants to know what comes on top of the usual height.
            let more = number((height - content.size * 1.2).max(0.0));
            part.push(format!("  .lineSpacing({more})"));
        }
        if content.sizing != TextSizing::AutoWidth {
            let align = match content.align {
                TextAlign::Left | TextAlign::Justified => ".leading",
                TextAlign::Center => ".center",
                TextAlign::Right => ".trailing",
            };
            part.push(format!("  .multilineTextAlignment({align})"));
        }
        if let Some(lines) = content.max_lines {
            part.push(format!("  .lineLimit({lines})"));
        }
        if let Some(fill) = this.fills().next_back() {
            let fill = self.fill(fill, this.node.size);
            part.push(format!("  .foregroundStyle({fill})"));
        }
        part
    }

    /// In SwiftUI, every change wraps the view, so the inner ones come first.
    fn changes(&self, this: &Element, parent: Option<&Element>) -> Vec<String> {
        let mut changes = vec![];
        let node = &this.node;
        let is_box = matches!(this.content, Content::Children(_));
        if let Some(layout) = this.flow().filter(|layout| layout.padding != [0.0; 4]) {
            let [top, right, bottom, left] = layout.padding.map(number);
            changes.push(format!(
                ".padding(EdgeInsets(top: {top}, leading: {left}, bottom: {bottom}, trailing: {right}))"
            ));
        }
        self.frame(this, parent, &mut changes);
        let shape = shape(this);
        if is_box {
            // The first one is directly behind the content.
            for fill in this.fills().rev() {
                let fill = self.fill(fill, node.size);
                changes.push(format!(".background({fill}, in: {shape})"));
            }
            let clips = matches!(node.kind, NodeKind::Frame { clip: true });
            if clips && this.children().next().is_some() {
                changes.push(format!(".clipShape({shape})"));
            }
            if let Some((stroke, color)) = this.stroke() {
                let color = self.color(color, stroke.fill.opacity);
                let width = stroke.even_width().unwrap_or(stroke.width);
                let style = match stroke.dashes {
                    Some(dashes) => format!(
                        "style: StrokeStyle(lineWidth: {}, dash: [{}, {}])",
                        number(width),
                        number(dashes.length),
                        number(dashes.gap)
                    ),
                    None => format!("lineWidth: {}", number(width)),
                };
                let line = match stroke.position {
                    StrokePosition::Inside => "strokeBorder",
                    StrokePosition::Center | StrokePosition::Outside => "stroke",
                };
                let mut border = format!("{shape}.{line}({color}, {style})");
                if stroke.position == StrokePosition::Outside {
                    border += &format!(".padding({})", number(-width / 2.0));
                }
                changes.push(format!(".overlay({border})"));
            }
        }
        for effect in this
            .effects()
            .filter(|_| !matches!(this.content, Content::Picture(..)))
        {
            match effect.kind {
                EffectKind::DropShadow(shadow) => {
                    let color = self.color(shadow.color, 1.0);
                    let blur = number(shadow.blur / 2.0);
                    let (x, y) = (number(shadow.offset.x), number(shadow.offset.y));
                    changes.push(format!(
                        ".shadow(color: {color}, radius: {blur}, x: {x}, y: {y})"
                    ));
                }
                EffectKind::LayerBlur(blur) => {
                    changes.push(format!(".blur(radius: {})", number(blur.blur / 2.0)));
                }
                EffectKind::BackgroundBlur(_) | EffectKind::Glass(_) => {
                    changes.push(format!(".background(.ultraThinMaterial, in: {shape})"));
                }
                EffectKind::InnerShadow(_) => {
                    changes.push("// the inner shadow is missing".to_owned());
                }
                EffectKind::Noise(_) | EffectKind::Texture(_) => {}
            }
        }
        if node.opacity < 1.0 && !matches!(this.content, Content::Picture(..)) {
            changes.push(format!(".opacity({})", number(node.opacity)));
        }
        let turn = node.transform;
        if turn.flip_x || turn.flip_y {
            let sign = |flip| if flip { -1 } else { 1 };
            let (x, y) = (sign(turn.flip_x), sign(turn.flip_y));
            changes.push(format!(".scaleEffect(x: {x}, y: {y})"));
        }
        if turn.rotation != 0.0 {
            changes.push(format!(
                ".rotationEffect(.degrees({}))",
                number(turn.rotation)
            ));
        }
        if parent.is_some_and(|parent| parent.flow().is_none()) {
            let place = this.place();
            let (x, y) = (number(place.x), number(place.y));
            changes.push(format!(".offset(x: {x}, y: {y})"));
        }
        changes
    }

    fn frame(&self, this: &Element, parent: Option<&Element>, changes: &mut Vec<String>) {
        let align = match (this.flow(), &this.content) {
            (Some(layout), _) => layout.align,
            (None, Content::Text(content)) => Alignment {
                horizontal: match content.align {
                    TextAlign::Left | TextAlign::Justified => Align::Start,
                    TextAlign::Center => Align::Center,
                    TextAlign::Right => Align::End,
                },
                ..Alignment::default()
            },
            _ => Alignment::default(),
        };
        let align = match (align.vertical, align.horizontal) {
            (Align::Start, Align::Start) => ".topLeading",
            (Align::Start, Align::End) => ".topTrailing",
            (Align::End, Align::Start) => ".bottomLeading",
            (Align::End, Align::End) => ".bottomTrailing",
            (Align::Center, align) => horizontal(align),
            (align, Align::Center) => vertical(align),
        };
        let is_empty = this.children().next().is_none();
        let align = match &this.content {
            Content::Text(_) => format!(", alignment: {align}"),
            Content::Children(_) if !is_empty => format!(", alignment: {align}"),
            // Nothing is inside that could be moved.
            Content::Children(_) | Content::Picture(..) => String::new(),
        };
        // A frame takes either fixed lengths or limits.
        let lengths = this.lengths(parent);
        let (mut fixed, mut filled) = (vec![], vec![]);
        for (length, name, limit) in [
            (lengths[0], "width", "maxWidth"),
            (lengths[1], "height", "maxHeight"),
        ] {
            match length {
                Length::Hug => {}
                Length::Fill => filled.push(format!("{limit}: .infinity")),
                Length::Fixed(length) => fixed.push(format!("{name}: {}", number(length))),
            }
        }
        for sizes in [fixed, filled] {
            if !sizes.is_empty() {
                changes.push(format!(".frame({}{align})", sizes.join(", ")));
            }
        }
    }

    fn fill(&self, fill: &Fill, size: Size) -> String {
        let Some(gradient) = fill.gradient() else {
            let color = fill.color().unwrap_or(Color::hex(0));
            return self.color(color, fill.opacity);
        };
        let stops = native::stops(gradient, fill)
            .into_iter()
            .map(|(offset, color)| {
                let color = self.color(color, 1.0);
                format!(".init(color: {color}, location: {})", number(offset))
            });
        let stops = format!("stops: [{}]", stops.collect::<Vec<_>>().join(", "));
        let ends = native::ends(gradient, size);
        let [start, end] =
            ends.map(|end| format!("UnitPoint(x: {}, y: {})", number(end.x), number(end.y)));
        if native::is_radial(gradient) {
            let across = ends[1] - ends[0];
            let radius = (across.x * size.width).hypot(across.y * size.height);
            let radius = number(radius);
            return format!(
                "RadialGradient({stops}, center: {start}, startRadius: 0, endRadius: {radius})"
            );
        }
        match gradient.kind {
            GradientKind::Angular => {
                let across = ends[1] - ends[0];
                let angle = (across.y * size.height).atan2(across.x * size.width);
                let angle = angle.to_degrees();
                let angle = number(angle);
                format!("AngularGradient({stops}, center: {start}, angle: .degrees({angle}))")
            }
            _ => format!("LinearGradient({stops}, startPoint: {start}, endPoint: {end})"),
        }
    }

    fn color(&self, color: Color, opacity: f64) -> String {
        match self.names.find(color) {
            Some(name) if opacity < 1.0 => format!("Color.{name}.opacity({})", number(opacity)),
            Some(name) => format!("Color.{name}"),
            None => plain_color(color.with_alpha(color.alpha * opacity as f32)),
        }
    }
}

fn plain_color(color: Color) -> String {
    match color.to_bytes() {
        [255, 255, 255, 255] => return "Color.white".to_owned(),
        [0, 0, 0, 255] => return "Color.black".to_owned(),
        _ => {}
    }
    let [red, green, blue, alpha] = color.to_bytes();
    let parts = [red, green, blue].map(|part| format!("{part} / 255"));
    let [red, green, blue] = parts;
    match alpha {
        255 => format!("Color(red: {red}, green: {green}, blue: {blue})"),
        _ => {
            let alpha = number(f64::from(alpha) / 255.0);
            format!("Color(red: {red}, green: {green}, blue: {blue}, opacity: {alpha})")
        }
    }
}

fn shape(this: &Element) -> String {
    if this.node.kind == NodeKind::FULL_ELLIPSE {
        return "Ellipse()".to_owned();
    }
    let [top_left, top_right, bottom_right, bottom_left] = this.node.corner_radii.map(number);
    if this.node.corner_radii == [0.0; 4] {
        "Rectangle()".to_owned()
    } else if this.node.corner_radii == [this.node.corner_radii[0]; 4] {
        format!("RoundedRectangle(cornerRadius: {top_left})")
    } else {
        format!(
            "UnevenRoundedRectangle(topLeadingRadius: {top_left}, bottomLeadingRadius: {bottom_left}, bottomTrailingRadius: {bottom_right}, topTrailingRadius: {top_right})"
        )
    }
}

fn weight(weight: u16) -> &'static str {
    match weight {
        ..150 => ".ultraLight",
        150..250 => ".thin",
        250..350 => ".light",
        350..450 => ".regular",
        450..550 => ".medium",
        550..650 => ".semibold",
        650..750 => ".bold",
        750..850 => ".heavy",
        _ => ".black",
    }
}

fn horizontal(align: Align) -> &'static str {
    match align {
        Align::Start => ".leading",
        Align::Center => ".center",
        Align::End => ".trailing",
    }
}

fn vertical(align: Align) -> &'static str {
    match align {
        Align::Start => ".top",
        Align::Center => ".center",
        Align::End => ".bottom",
    }
}
