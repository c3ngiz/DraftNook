//! Small documents that every vector format has to write.

use draftnook_doc::kurbo::Rect;
use draftnook_doc::{
    BlendMode, Color, Dashes, Document, Fill, LineCap, LineEnd, LineJoin, MaskMode, Node, NodeKind,
    Parent, Stroke, StrokePosition,
};

pub struct Case {
    pub name: &'static str,
    pub document: Document,
    /// How many pixels may differ visibly, because of another way to calculate.
    pub different: usize,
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
        }
    }
}

pub fn cases() -> Vec<Case> {
    vec![shapes(), strokes(), groups(), masks(), blend_modes()]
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
