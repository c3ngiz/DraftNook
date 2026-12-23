//! Jetpack Compose 1.9 and later.

use draftnook_doc::kurbo::Size;
use draftnook_doc::{
    Align, Color, Direction, EffectKind, Fill, Gap, GradientKind, NodeKind, Shadow, TextAlign,
    TextContent,
};
use draftnook_text::shown_text;

use super::model::{Content, Element, Model};
use super::native::{self, Length, Names, Part, call, indent, line, named, string_with_dollar};
use super::{capital, number, pascal};

const IMPORTS: [&str; 16] = [
    "import androidx.compose.foundation.*",
    "import androidx.compose.foundation.layout.*",
    "import androidx.compose.foundation.shape.*",
    "import androidx.compose.material3.Text",
    "import androidx.compose.runtime.Composable",
    "import androidx.compose.ui.*",
    "import androidx.compose.ui.draw.*",
    "import androidx.compose.ui.graphics.*",
    "import androidx.compose.ui.graphics.shadow.Shadow",
    "import androidx.compose.ui.layout.ContentScale",
    "import androidx.compose.ui.res.painterResource",
    "import androidx.compose.ui.text.TextStyle",
    "import androidx.compose.ui.text.font.*",
    "import androidx.compose.ui.text.style.*",
    "import androidx.compose.ui.tooling.preview.Preview",
    "import androidx.compose.ui.unit.*",
];

pub(crate) fn compose(model: &Model) -> String {
    let writer = Writer {
        model,
        names: Names::new(model),
    };
    let mut lines: Part = native::NOTICE.map(str::to_owned).into();
    lines.push(String::new());
    lines.extend(IMPORTS.map(str::to_owned));
    let imports = lines.len();
    for (name, color) in writer.names.iter() {
        let color = plain_color(color);
        lines.push(format!("private val {} = {color}", capital(name)));
    }
    for family in native::families(&model.root) {
        let file = super::kebab(family).replace('-', "_");
        let name = font_name(family);
        lines.push(format!(
            "private val {name} = FontFamily(Font(R.font.{file}))"
        ));
    }
    if lines.len() > imports {
        lines.insert(imports, String::new());
    }
    lines.extend(["", "@Preview", "@Composable"].map(str::to_owned));
    lines.push(format!("fun {}() {{", pascal(&model.root.node.name)));
    lines.extend(indent(writer.element(&model.root, None)));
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
        let modifier = self.modifier(this, parent);
        part.extend(match &this.content {
            Content::Picture(index, _) => {
                let name = self.model.pictures[*index].0.trim_end_matches(".svg");
                let name = name.replace('-', "_");
                let arguments = [
                    Some(line(format!("painterResource(R.drawable.{name})"))),
                    Some(line("contentDescription = null")),
                    modifier,
                    Some(line("contentScale = ContentScale.FillBounds")),
                ];
                call("Image", arguments.into_iter().flatten().collect())
            }
            Content::Text(content) => self.text(this, content, modifier),
            Content::Children(_) => self.children(this, modifier),
        });
        part
    }

    fn children(&self, this: &Element, modifier: Option<Part>) -> Part {
        let mut arguments: Vec<_> = modifier.into_iter().collect();
        let name = match this.flow() {
            None => "Box",
            Some(layout) => {
                let align = layout.align;
                let (is_row, along, across) = match layout.direction {
                    Direction::Row => (true, align.horizontal, align.vertical),
                    Direction::Column => (false, align.vertical, align.horizontal),
                };
                let align_word = |align, is_row| match (align, is_row) {
                    (Align::Start, true) => "Alignment.Start",
                    (Align::Center, true) => "Alignment.CenterHorizontally",
                    (Align::End, true) => "Alignment.End",
                    (Align::Start, false) => "Alignment.Top",
                    (Align::Center, false) => "Alignment.CenterVertically",
                    (Align::End, false) => "Alignment.Bottom",
                };
                let along = match layout.gap {
                    Gap::Auto => "Arrangement.SpaceBetween".to_owned(),
                    Gap::Fixed(gap) => {
                        let align = align_word(along, is_row);
                        format!("Arrangement.spacedBy({}, {align})", dp(gap))
                    }
                };
                let across = align_word(across, !is_row);
                let (name, along_name, across_name) = match is_row {
                    true => ("Row", "horizontalArrangement", "verticalAlignment"),
                    false => ("Column", "verticalArrangement", "horizontalAlignment"),
                };
                arguments.push(line(format!("{along_name} = {along}")));
                arguments.push(line(format!("{across_name} = {across}")));
                name
            }
        };
        let mut part = call(name, arguments);
        if this.children().next().is_none() {
            return part;
        }
        if let Some(last) = part.last_mut() {
            last.push_str(" {");
        }
        for child in this.children() {
            part.extend(indent(self.element(child, Some(this))));
        }
        part.push("}".to_owned());
        part
    }

    fn text(&self, this: &Element, content: &TextContent, modifier: Option<Part>) -> Part {
        let text = string_with_dollar(&shown_text(&content.text, content.case));
        let mut arguments = vec![line(text)];
        arguments.extend(modifier);
        let mut style = vec![];
        if let Some(fill) = this.fills().next_back() {
            let name = if fill.gradient().is_some() {
                "brush"
            } else {
                "color"
            };
            style.push(format!("{name} = {}", self.fill(fill, this.node.size)));
        }
        style.push(format!("fontFamily = {}", font_name(&content.family)));
        style.push(format!("fontSize = {}.sp", number(content.size)));
        style.push(format!("fontWeight = FontWeight({})", content.weight));
        if content.italic {
            style.push("fontStyle = FontStyle.Italic".to_owned());
        }
        if content.letter_spacing != 0.0 {
            // Four digits, because this is a share of the size.
            let spacing = (content.letter_spacing * 100.0).round() / 10_000.0;
            style.push(format!("letterSpacing = ({spacing}).em"));
        }
        let decoration = match (content.underline, content.strikethrough) {
            (false, false) => None,
            (true, false) => Some("Underline"),
            (false, true) => Some("LineThrough"),
            (true, true) => Some("Underline + TextDecoration.LineThrough"),
        };
        if let Some(decoration) = decoration {
            style.push(format!("textDecoration = TextDecoration.{decoration}"));
        }
        let align = match content.align {
            TextAlign::Left => None,
            TextAlign::Center => Some("Center"),
            TextAlign::Right => Some("End"),
            TextAlign::Justified => Some("Justify"),
        };
        if let Some(align) = align {
            style.push(format!("textAlign = TextAlign.{align}"));
        }
        let height = content.line_height.unwrap_or(content.size * 1.2);
        style.push(format!("lineHeight = {}.sp", number(height)));
        if let Some(lines) = content.max_lines {
            arguments.push(line(format!("maxLines = {lines}")));
            arguments.push(line("overflow = TextOverflow.Ellipsis"));
        }
        let style = call("TextStyle", style.into_iter().map(line).collect());
        arguments.push(named("style", " = ", style));
        call("Text", arguments)
    }

    /// In Compose, every change is around the ones after it, so the outer ones come first.
    fn modifier(&self, this: &Element, parent: Option<&Element>) -> Option<Part> {
        let mut changes = vec![];
        let node = &this.node;
        if parent.is_some_and(|parent| parent.flow().is_none()) {
            let place = this.place();
            changes.push(format!(".offset({}, {})", dp(place.x), dp(place.y)));
        }
        let direction = parent
            .and_then(Element::flow)
            .map(|layout| layout.direction);
        for (length, name, full, along) in [
            (
                this.lengths(parent)[0],
                "width",
                "fillMaxWidth",
                Direction::Row,
            ),
            (
                this.lengths(parent)[1],
                "height",
                "fillMaxHeight",
                Direction::Column,
            ),
        ] {
            match length {
                Length::Hug => {}
                Length::Fill if direction == Some(along) => changes.push(".weight(1f)".to_owned()),
                Length::Fill => changes.push(format!(".{full}()")),
                Length::Fixed(length) => changes.push(format!(".{name}({})", dp(length))),
            }
        }
        if let Content::Picture(..) = this.content {
            return modifier(changes);
        }
        let turn = node.transform;
        if turn.rotation != 0.0 {
            changes.push(format!(".rotate({}f)", number(turn.rotation)));
        }
        if turn.flip_x || turn.flip_y {
            let sign = |flip| if flip { "-1f" } else { "1f" };
            let (x, y) = (sign(turn.flip_x), sign(turn.flip_y));
            changes.push(format!(".scale({x}, {y})"));
        }
        if node.opacity < 1.0 {
            changes.push(format!(".alpha({}f)", number(node.opacity)));
        }
        let is_box = matches!(this.content, Content::Children(_));
        let shape = shape(this);
        let mut inner = vec![];
        for effect in this.effects() {
            match effect.kind {
                EffectKind::DropShadow(shadow) if is_box => {
                    changes.push(format!(".dropShadow({shape}, {})", self.shadow(shadow)));
                }
                EffectKind::InnerShadow(shadow) if is_box => {
                    inner.push(format!(".innerShadow({shape}, {})", self.shadow(shadow)));
                }
                EffectKind::DropShadow(_) | EffectKind::InnerShadow(_) => {
                    changes.push("// the shadow of the text is missing".to_owned());
                }
                EffectKind::LayerBlur(blur) => {
                    changes.push(format!(".blur({})", dp(blur.blur / 2.0)));
                }
                EffectKind::BackgroundBlur(_) | EffectKind::Glass(_) => {
                    changes.push("// the blur behind this layer is missing".to_owned());
                }
                EffectKind::Noise(_) | EffectKind::Texture(_) => {}
            }
        }
        if is_box {
            let clips = matches!(node.kind, NodeKind::Frame { clip: true });
            if clips && this.children().next().is_some() {
                changes.push(format!(".clip({shape})"));
            }
            for fill in this.fills() {
                changes.push(format!(
                    ".background({}, {shape})",
                    self.fill(fill, node.size)
                ));
            }
            changes.extend(inner);
            if let Some((stroke, color)) = this.stroke() {
                let color = self.color(color, stroke.fill.opacity);
                let width = dp(stroke.even_width().unwrap_or(stroke.width));
                changes.push(format!(".border({width}, {color}, {shape})"));
            }
        }
        if let Some(layout) = this.flow().filter(|layout| layout.padding != [0.0; 4]) {
            let [top, right, bottom, left] = layout.padding.map(dp);
            changes.push(format!(".padding({left}, {top}, {right}, {bottom})"));
        }
        modifier(changes)
    }

    fn shadow(&self, shadow: Shadow) -> String {
        let (radius, spread) = (dp(shadow.blur), dp(shadow.spread));
        let color = self.color(shadow.color, 1.0);
        let (x, y) = (dp(shadow.offset.x), dp(shadow.offset.y));
        format!("Shadow({radius}, {color}, {spread}, DpOffset({x}, {y}))")
    }

    fn fill(&self, fill: &Fill, size: Size) -> String {
        let Some(gradient) = fill.gradient() else {
            let color = fill.color().unwrap_or(Color::hex(0));
            return self.color(color, fill.opacity);
        };
        let [start, end] = native::ends(gradient, size);
        let across = end - start;
        // Places are pixels in Compose, and not independent of the screen. So the gradient
        // goes from one side to the other, and its colors are moved.
        // shortcut: diagonal gradients become straight ones, change it when somebody needs them.
        let is_wide = (across.x * size.width).abs() > (across.y * size.height).abs();
        let (from, length) = match is_wide {
            true => (start.x, across.x),
            false => (start.y, across.y),
        };
        let is_linear = gradient.kind == GradientKind::Linear;
        let mut stops = native::stops(gradient, fill);
        if is_linear {
            stops
                .iter_mut()
                .for_each(|(offset, _)| *offset = from + *offset * length);
            stops.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        }
        let stops = stops.into_iter().map(|(offset, color)| {
            let color = self.color(color, 1.0);
            format!("{}f to {color}", number(offset))
        });
        let name = match gradient.kind {
            GradientKind::Linear if is_wide => "horizontalGradient",
            GradientKind::Linear => "verticalGradient",
            GradientKind::Radial | GradientKind::Diamond => "radialGradient",
            GradientKind::Angular => "sweepGradient",
        };
        format!("Brush.{name}({})", stops.collect::<Vec<_>>().join(", "))
    }

    fn color(&self, color: Color, opacity: f64) -> String {
        match self.names.find(color).map(capital) {
            Some(name) if opacity < 1.0 => format!("{name}.copy(alpha = {}f)", number(opacity)),
            Some(name) => name,
            None => plain_color(color.with_alpha(color.alpha * opacity as f32)),
        }
    }
}

fn modifier(changes: Vec<String>) -> Option<Part> {
    if changes.is_empty() {
        return None;
    }
    let length: usize = changes.iter().map(String::len).sum();
    let has_comment = changes.iter().any(|change| change.starts_with("//"));
    if length < 60 && !has_comment {
        return Some(line(format!("modifier = Modifier{}", changes.concat())));
    }
    let mut part = line("modifier = Modifier");
    part.extend(indent(changes));
    Some(part)
}

fn shape(this: &Element) -> String {
    if this.node.kind == NodeKind::FULL_ELLIPSE {
        return "RoundedCornerShape(50)".to_owned();
    }
    let radii = this.node.corner_radii;
    if radii == [0.0; 4] {
        return "RectangleShape".to_owned();
    }
    let radii = match radii == [radii[0]; 4] {
        true => dp(radii[0]),
        false => radii.map(dp).join(", "),
    };
    format!("RoundedCornerShape({radii})")
}

fn plain_color(color: Color) -> String {
    let [red, green, blue, alpha] = color.to_bytes();
    format!("Color(0x{alpha:02X}{red:02X}{green:02X}{blue:02X})")
}

fn font_name(family: &str) -> String {
    format!("{}Font", pascal(family))
}

fn dp(length: f64) -> String {
    match number(length) {
        length if length.starts_with('-') => format!("({length}).dp"),
        length => format!("{length}.dp"),
    }
}
