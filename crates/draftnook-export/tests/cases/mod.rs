//! Small documents that every vector format has to write.

use draftnook_doc::kurbo::{Rect, Vec2};
use draftnook_doc::{
    Asset, BlendMode, Blur, Color, Dashes, Document, Effect, EffectKind, Fill, Glass, Gradient,
    GradientKind, GradientStop, ImageFormat, ImageMode, LineCap, LineEnd, LineJoin, MaskMode, Node,
    NodeKind, Noise, Paint, Parent, Progress, Shadow, Stroke, StrokePosition, TextContent, Texture,
};
use draftnook_scene::{Scene, build_layers};
use draftnook_text::Fonts;
use resvg::tiny_skia::{ColorU8, Pixmap};

pub struct Case {
    pub name: &'static str,
    pub document: Document,
    /// How many pixels may differ visibly, because of another way to calculate.
    pub different: usize,
    /// What cannot be written like on the canvas.
    pub notes: Vec<&'static str>,
}

impl Case {
    pub fn scene(&self, fonts: &Fonts) -> Scene {
        let layers = &self.document.pages()[0].children;
        build_layers(&self.document, layers, fonts)
    }
}

/// Edges are smoothed in 16 steps. Numbers with three decimals move them by up to three.
const EDGE: u8 = 48;

/// How much a channel of a pixel differs at most, and how many pixels differ visibly. Some
/// programs leave out a last pixel that is only partly covered.
pub fn difference(expected: &draftnook_render::Pixmap, actual: &[u8], width: u32) -> (u8, usize) {
    fn rows(data: &[u8], width: u32) -> std::slice::Chunks<'_, u8> {
        data.chunks(4 * width as usize)
    }
    let rows = rows(expected.data(), expected.width()).zip(rows(actual, width));
    let pairs = rows.flat_map(|(a, b)| a.chunks(4).zip(b.chunks(4)));
    let differences = pairs.map(|(a, b)| {
        let channels = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
        channels.max().unwrap()
    });
    let differences: Vec<_> = differences.collect();
    let visible = differences.iter().filter(|difference| **difference > EDGE);
    (*differences.iter().max().unwrap(), visible.count())
}

const VIOLET: Color = Color::hex(0x7C3AED);
const ORANGE: Color = Color::hex(0xF2A33A);

struct Builder {
    document: Document,
    page: Parent,
}

impl Builder {
    fn new() -> Self {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        Self { document, page }
    }

    fn add(&mut self, node: Node) -> Parent {
        Parent::Node(self.document.add_node(node).unwrap())
    }

    fn shape(&mut self, kind: NodeKind, x: f64, change: impl FnOnce(&mut Node)) {
        let rect = Rect::new(x, 0.0, x + 40.0, 30.0);
        let mut node = Node::shape(self.page, "Shape", rect, VIOLET, kind);
        change(&mut node);
        self.add(node);
    }

    fn case(self, name: &'static str, different: usize) -> Case {
        Case {
            name,
            document: self.document,
            different,
            notes: vec![],
        }
    }
}

pub fn cases() -> Vec<Case> {
    vec![
        shapes(),
        strokes(),
        groups(),
        masks(),
        blend_modes(),
        text(),
        tabular_numbers(),
        gradients(),
        pictured_gradients(),
        images(),
        soft_effects(),
        pictured_effects(),
        glass(),
        blend_in_a_frame(),
    ]
}

fn shapes() -> Case {
    let mut builder = Builder::new();
    builder.shape(NodeKind::Rectangle, 0.0, |_| {});
    builder.shape(NodeKind::Rectangle, 50.0, |node| {
        node.corner_radii = [8.0; 4]
    });
    builder.shape(NodeKind::Rectangle, 100.0, |node| {
        node.corner_radii = [8.0, 0.0, 15.0, 2.0];
        node.transform.rotation = 20.0;
    });
    builder.shape(NodeKind::Rectangle, 150.0, |node| {
        node.corner_radii = [8.0; 4];
        node.corner_smoothing = 1.0;
        node.fills[0].opacity = 0.5;
    });
    builder.shape(NodeKind::FULL_ELLIPSE, 200.0, |_| {});
    let star = NodeKind::Star {
        points: 5,
        inner_ratio: 0.4,
    };
    builder.shape(star, 250.0, |node| {
        node.fills.push(Fill {
            opacity: 0.3,
            ..Fill::solid(ORANGE)
        });
    });
    builder.case("shapes", 0)
}

fn strokes() -> Case {
    let mut builder = Builder::new();
    let positions = [
        StrokePosition::Inside,
        StrokePosition::Center,
        StrokePosition::Outside,
    ];
    for (index, position) in positions.into_iter().enumerate() {
        let stroke = Stroke {
            position,
            join: LineJoin::Round,
            ..Stroke::solid(ORANGE, 4.0)
        };
        let x = 60.0 * index as f64;
        builder.shape(NodeKind::Rectangle, x, |node| {
            node.strokes = vec![stroke.clone()]
        });
        let polygon = NodeKind::Polygon { points: 3 };
        builder.shape(polygon, x + 180.0, |node| node.strokes = vec![stroke]);
    }
    let line = NodeKind::Line {
        start: LineEnd::Plain,
        end: LineEnd::Arrow,
    };
    builder.shape(line, 360.0, |node| {
        node.size.height = 0.0;
        node.fills.clear();
        node.strokes = vec![Stroke {
            cap: LineCap::Round,
            ..Stroke::solid(ORANGE, 3.0)
        }];
    });
    builder.shape(NodeKind::Rectangle, 420.0, |node| {
        node.strokes = vec![Stroke {
            sides: Some([1.0, 0.0, 6.0, 3.0]),
            ..Stroke::border(ORANGE, 1.0)
        }];
    });
    builder.shape(NodeKind::Rectangle, 480.0, |node| {
        node.fills.clear();
        node.strokes = vec![Stroke {
            dashes: Some(Dashes {
                length: 6.0,
                gap: 4.0,
            }),
            ..Stroke::solid(ORANGE, 2.0)
        }];
    });
    builder.case("strokes", 0)
}

fn groups() -> Case {
    let mut builder = Builder::new();
    let rect = Rect::new(0.0, 0.0, 60.0, 40.0);
    let mut frame = Node::frame(builder.page, "Frame", rect);
    frame.corner_radii = [10.0; 4];
    frame.opacity = 0.6;
    let frame = builder.add(frame);
    for (x, color) in [(-10.0, VIOLET), (15.0, ORANGE), (45.0, VIOLET)] {
        let rect = Rect::new(x, 20.0, x + 30.0, 50.0);
        builder.add(Node::rectangle(frame, "Inside", rect, color));
    }
    builder.case("groups", 0)
}

fn masks() -> Case {
    let mut builder = Builder::new();
    for (index, mode) in [MaskMode::Alpha, MaskMode::Brightness, MaskMode::Outline]
        .into_iter()
        .enumerate()
    {
        let x = 50.0 * index as f64;
        let rect = Rect::new(x, 0.0, x + 40.0, 40.0);
        let group = Node::shape(builder.page, "Group", rect, VIOLET, NodeKind::Group);
        let group = builder.add(group);
        let color = VIOLET.with_alpha(0.7);
        let rect = Rect::new(0.0, 0.0, 40.0, 40.0);
        let mut mask = Node::shape(group, "Mask", rect, color, NodeKind::FULL_ELLIPSE);
        mask.mask = Some(mode);
        builder.add(mask);
        let content = Rect::new(0.0, 10.0, 40.0, 40.0);
        builder.add(Node::rectangle(group, "Content", content, ORANGE));
    }
    // resvg cuts with a mask that is smoothed once more.
    builder.case("masks", 4)
}

fn blend_modes() -> Case {
    let mut builder = Builder::new();
    let rect = Rect::new(0.0, 0.0, 320.0, 20.0);
    builder.add(Node::rectangle(builder.page, "Below", rect, VIOLET));
    let known = BlendMode::ALL
        .into_iter()
        .filter(|(mode, _)| !matches!(mode, BlendMode::LinearBurn | BlendMode::LinearDodge));
    for (index, (mode, _)) in known.enumerate() {
        let x = 20.0 * index as f64;
        let rect = Rect::new(x, 5.0, x + 15.0, 30.0);
        let mut node = Node::rectangle(builder.page, "Above", rect, ORANGE);
        match index % 2 {
            0 => node.blend = Some(mode),
            _ => node.fills[0].blend = mode,
        }
        builder.add(node);
    }
    builder.case("blend modes", 0)
}

fn text() -> Case {
    let mut builder = Builder::new();
    for (index, underline) in [false, true].into_iter().enumerate() {
        let mut content = TextContent::new("Größe <b>\nab 🙂");
        content.underline = underline;
        content.letter_spacing = 5.0;
        let place = Rect::new(0.0, 60.0 * index as f64, 120.0, 60.0 * index as f64 + 50.0);
        let mut node = Node::shape(builder.page, "Text", place, VIOLET, NodeKind::Text(content));
        if underline {
            node.fills = vec![gradient(GradientKind::Linear)];
            node.transform.rotation = 10.0;
        }
        builder.add(node);
    }
    builder.case("text", 0)
}

/// The digits are other glyphs than usual, which the files have to use as well.
fn tabular_numbers() -> Case {
    let mut builder = Builder::new();
    let mut content = TextContent::new("111.10\n888.88");
    content.tabular_numbers = true;
    let place = Rect::new(0.0, 0.0, 120.0, 50.0);
    let kind = NodeKind::Text(content);
    builder.add(Node::shape(builder.page, "Text", place, VIOLET, kind));
    builder.case("tabular numbers", 0)
}

fn gradient(kind: GradientKind) -> Fill {
    let stops = [(0.0, VIOLET), (0.6, ORANGE), (1.0, ORANGE.with_alpha(0.2))];
    let stops = stops.map(|(offset, color)| GradientStop { offset, color });
    Fill {
        paint: Paint::Gradient(Gradient::new(kind, stops.to_vec())),
        opacity: 0.8,
        ..Fill::solid(VIOLET)
    }
}

fn gradients() -> Case {
    let mut builder = Builder::new();
    for (index, kind) in [GradientKind::Linear, GradientKind::Radial]
        .into_iter()
        .enumerate()
    {
        let x = 50.0 * index as f64;
        builder.shape(NodeKind::Rectangle, x, |node| {
            node.fills = vec![gradient(kind)];
            node.transform.rotation = 30.0;
        });
        builder.shape(NodeKind::Rectangle, x + 100.0, |node| {
            node.fills.clear();
            node.strokes = vec![Stroke {
                fill: gradient(kind),
                ..Stroke::solid(VIOLET, 6.0)
            }];
        });
    }
    builder.case("gradients", 0)
}

fn pictured_gradients() -> Case {
    let mut builder = Builder::new();
    for (index, kind) in [GradientKind::Angular, GradientKind::Diamond]
        .into_iter()
        .enumerate()
    {
        builder.shape(NodeKind::FULL_ELLIPSE, 50.0 * index as f64, |node| {
            node.fills = vec![gradient(kind)];
        });
    }
    let mut case = builder.case("pictured gradients", 0);
    case.notes = vec![
        "angular gradients are pictures",
        "diamond gradients are pictures",
    ];
    case
}

fn images() -> Case {
    let mut builder = Builder::new();
    let mut picture = Pixmap::new(80, 40).unwrap();
    let (width, height) = (picture.width(), picture.height());
    for (index, pixel) in picture.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (index as u32 % width, index as u32 / width);
        let color = [(255 * x / width) as u8, (255 * y / height) as u8, 128];
        *pixel = ColorU8::from_rgba(color[0], color[1], color[2], 255).premultiply();
    }
    let asset = builder.document.add_asset(Asset {
        format: ImageFormat::Png,
        width,
        height,
        bytes: picture.encode_png().unwrap().into(),
    });
    let modes = [
        ImageMode::Fill,
        ImageMode::Fit,
        ImageMode::Crop(Rect::new(0.2, 0.2, 0.8, 0.9)),
        ImageMode::Tile { scale: 0.25 },
    ];
    for (index, mode) in modes.into_iter().enumerate() {
        builder.shape(NodeKind::FULL_ELLIPSE, 50.0 * index as f64, |node| {
            node.fills[0].paint = Paint::Image { asset, mode };
            node.fills[0].opacity = 0.7;
        });
    }
    // resvg smooths the edge of a clipped image once more.
    let mut case = builder.case("images", 80);
    case.notes = vec!["repeated images and images in strokes are one picture"];
    case
}

fn shadow(spread: f64) -> Shadow {
    Shadow {
        offset: Vec2::new(4.0, 6.0),
        blur: 8.0,
        spread,
        color: Color::hex(0).with_alpha(0.5),
    }
}

fn blur(blur: f64) -> Blur {
    Blur {
        blur,
        progress: None,
    }
}

/// Everything that a blur can describe.
fn soft_effects() -> Case {
    let mut builder = Builder::new();
    let changes: [fn(&mut Node); 4] = [
        |node| node.effects = vec![Effect::new(EffectKind::DropShadow(shadow(3.0)))],
        |node| {
            node.effects = vec![Effect::new(EffectKind::DropShadow(shadow(0.0)))];
            node.fills[0].opacity = 0.4;
            node.transform.rotation = 30.0;
        },
        |node| {
            node.effects = vec![Effect::new(EffectKind::LayerBlur(blur(6.0)))];
            node.opacity = 0.7;
        },
        |node| {
            node.kind = NodeKind::Polygon { points: 5 };
            node.effects = vec![Effect::new(EffectKind::DropShadow(shadow(4.0)))];
        },
    ];
    for (index, change) in changes.into_iter().enumerate() {
        builder.shape(NodeKind::Rectangle, 70.0 * index as f64, change);
    }
    builder.case("soft effects", 0)
}

fn pictured_effects() -> Case {
    let mut builder = Builder::new();
    let noise = Noise {
        size: 3.0,
        density: 0.4,
        color: Color::hex(0),
    };
    let progress = Blur {
        progress: Some(Progress::DOWN),
        ..blur(10.0)
    };
    let texture = Texture {
        size: 6.0,
        depth: 3.0,
    };
    let kinds = [
        EffectKind::InnerShadow(shadow(0.0)),
        EffectKind::Noise(noise),
        EffectKind::LayerBlur(progress),
        EffectKind::Texture(texture),
        EffectKind::DropShadow(shadow(0.0)),
    ];
    for (index, kind) in kinds.into_iter().enumerate() {
        let is_drop = matches!(kind, EffectKind::DropShadow(_));
        builder.shape(NodeKind::Rectangle, 70.0 * index as f64, |node| {
            node.effects = vec![Effect::new(kind)];
            node.strokes = vec![Stroke::solid(ORANGE, 2.0)];
            if is_drop {
                node.fills.clear();
            }
        });
    }
    let mut case = builder.case("pictured effects", 0);
    case.notes = vec![
        "blurred layers are pictures",
        "inner shadows are pictures",
        "layers with a texture are pictures",
        "noise is a picture",
        "some shadows are pictures",
    ];
    case
}

fn glass() -> Case {
    let mut builder = Builder::new();
    let mut below = Node::frame(builder.page, "Frame", Rect::new(-10.0, -10.0, 80.0, 60.0));
    below.fills = vec![gradient(GradientKind::Linear), Fill::solid(ORANGE)];
    builder.add(below);
    builder.shape(NodeKind::Rectangle, 0.0, |_| {});
    let rect = Rect::new(20.0, 10.0, 60.0, 40.0);
    let color = Color::hex(0xFFFFFF).with_alpha(0.2);
    let mut node = Node::rectangle(builder.page, "Glass", rect, color);
    node.corner_radii = [8.0; 4];
    node.effects = vec![Effect::new(EffectKind::Glass(Glass {
        blur: blur(6.0),
        depth: 8.0,
        strength: 0.6,
        angle: 0.0,
    }))];
    builder.add(node);
    let mut case = builder.case("glass", 0);
    case.notes = vec!["what is behind glass and background blurs is a picture"];
    case
}

/// The child is multiplied with the frame, although the frame cuts it.
fn blend_in_a_frame() -> Case {
    let mut builder = Builder::new();
    let mut frame = Node::frame(builder.page, "Frame", Rect::new(0.0, 0.0, 40.0, 40.0));
    frame.fills = vec![Fill::solid(VIOLET)];
    let frame = builder.add(frame);
    let rect = Rect::new(20.0, 20.0, 60.0, 60.0);
    let mut child = Node::rectangle(frame, "Child", rect, ORANGE);
    child.blend = Some(BlendMode::Multiply);
    builder.add(child);
    let mut case = builder.case("blend in a frame", 0);
    case.notes = vec!["blend modes do not mix with what is behind a mask or a clipped frame"];
    case
}
