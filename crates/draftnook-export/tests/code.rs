//! Compares generated code with saved texts. `UPDATE_REFERENCE=1` replaces them. Look at the
//! difference in Git then, because nothing else checks whether the new text is right.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::Path;

use draftnook_doc::kurbo::{Rect, Size, Vec2};
use draftnook_doc::{
    Align, Alignment, Annotation, AutoLayout, BindTarget, Collection, Color, Component, Dashes,
    Direction, Document, Effect, EffectKind, ExportFormat, ExportSetting, Fill, FillRule, Gap,
    Gradient, GradientKind, GradientStop, Grid, GridPlacement, History, Instance, Mode, Modes,
    Node, NodeId, NodeKind, Noise, Op, Outline, Paint, Parent, Prop, Property, PropertyKind,
    PropertyValue, Shadow, Sizing, Stroke, TextAlign, TextCase, TextContent, TextSizing, Track,
    Variable, VariableId, VariableKind, VariableValue, kurbo,
};
use draftnook_export::{Language, code};
use draftnook_text::Fonts;

const WHITE: Color = Color::hex(0xFFFFFF);
const INK: Color = Color::hex(0x15172A);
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

    fn add(&mut self, node: Node) -> NodeId {
        self.document.add_node(node).unwrap()
    }

    fn frame(&mut self, parent: Parent, name: &str, size: (f64, f64), layout: AutoLayout) -> Node {
        let mut node = Node::frame(parent, name, Rect::from_origin_size((0.0, 0.0), size));
        node.layout = Some(layout);
        node
    }

    fn text(&self, parent: NodeId, text: &str, change: impl FnOnce(&mut TextContent)) -> Node {
        let mut content = TextContent::new(text);
        change(&mut content);
        let kind = NodeKind::Text(content);
        let rect = Rect::new(0.0, 0.0, 120.0, 40.0);
        Node::shape(Parent::Node(parent), text, rect, INK, kind)
    }

    /// Returns the variables in the order of `values`, which are for the modes Light and Dark.
    fn variables(&mut self, values: Vec<(&str, VariableValue, VariableValue)>) -> Vec<VariableId> {
        let modes = ["Light", "Dark"].map(|name| Mode {
            id: self.document.reserve_mode_id(),
            name: name.to_owned(),
        });
        let variables = values.into_iter().map(|(name, light, dark)| Variable {
            id: self.document.reserve_variable_id(),
            name: name.to_owned(),
            kind: light.kind().unwrap(),
            values: BTreeMap::from([(modes[0].id, light), (modes[1].id, dark)]),
        });
        let variables: Vec<_> = variables.collect();
        let ids = variables.iter().map(|variable| variable.id).collect();
        let collection = Collection {
            id: self.document.reserve_collection_id(),
            name: "Theme".to_owned(),
            modes: modes.into(),
            variables,
        };
        let ops = vec![Op::SetCollections(vec![collection])];
        History::default().commit(&mut self.document, ops).unwrap();
        ids
    }
}

fn example(name: &str, document: Document, root: NodeId) -> (String, Document, NodeId) {
    (name.to_owned(), document, root)
}

fn padded(direction: Direction, gap: f64, padding: [f64; 4]) -> AutoLayout {
    AutoLayout {
        gap: Gap::Fixed(gap),
        padding,
        ..AutoLayout::new(direction)
    }
}

/// A row with a shadow. Its colors and distances come from variables.
fn card() -> (String, Document, NodeId) {
    let mut builder = Builder::new();
    let color = |value| VariableValue::Color(Color::hex(value));
    let ids = builder.variables(vec![
        ("surface/card", color(0xFFFFFF), color(0x15172A)),
        ("text/primary", color(0x15172A), color(0xF4F5FC)),
        (
            "space/m",
            VariableValue::Number(12.0),
            VariableValue::Number(12.0),
        ),
    ]);
    assert_eq!(
        builder.document.variable(ids[2]).unwrap().kind,
        VariableKind::Number
    );
    let with = |color: Color, id: VariableId| Color {
        variable: Some(id),
        ..color
    };
    let layout = AutoLayout {
        align: Alignment {
            vertical: Align::Center,
            ..Alignment::default()
        },
        ..padded(Direction::Row, 12.0, [12.0, 16.0, 12.0, 16.0])
    };
    let mut root = builder.frame(builder.page, "Card", (320.0, 72.0), layout);
    root.sizing = [Sizing::Fixed, Sizing::Hug];
    root.fills = vec![Fill::solid(with(WHITE, ids[0]))];
    root.corner_radii = [14.0; 4];
    root.strokes = vec![Stroke::border(ORANGE, 1.0)];
    root.effects = vec![Effect::new(EffectKind::DropShadow(Shadow {
        offset: Vec2::new(0.0, 8.0),
        blur: 24.0,
        spread: 0.0,
        color: INK.with_alpha(0.1),
    }))];
    root.bindings = BTreeMap::from([(BindTarget::Gap, ids[2]), (BindTarget::PaddingTop, ids[2])]);
    let root = builder.add(root);
    let dot = Rect::new(0.0, 0.0, 40.0, 40.0);
    let kind = NodeKind::FULL_ELLIPSE;
    builder.add(Node::shape(Parent::Node(root), "Dot", dot, VIOLET, kind));
    let mut labels = builder.frame(
        Parent::Node(root),
        "Labels",
        (100.0, 40.0),
        padded(Direction::Column, 2.0, [0.0; 4]),
    );
    labels.fills.clear();
    labels.sizing = [Sizing::Fill, Sizing::Hug];
    let labels = builder.add(labels);
    for (text, weight) in [("Corner Bakery", 600), ("Today", 400)] {
        let mut text = builder.text(labels, text, |content| content.weight = weight);
        text.fills = vec![Fill::solid(with(INK, ids[1]))];
        builder.add(text);
    }
    let mut dark = builder.frame(
        Parent::Node(root),
        "Badge",
        (10.0, 10.0),
        padded(Direction::Row, 0.0, [4.0, 13.0, 4.0, 13.0]),
    );
    dark.sizing = [Sizing::Hug; 2];
    dark.fills = vec![Fill::solid(with(WHITE, ids[0]))];
    let collection = &builder.document.collections()[0];
    dark.modes = Modes::from([(collection.id, collection.modes[1].id)]);
    let dark = builder.add(dark);
    let mut text = builder.text(dark, "New", |content| content.size = 13.0);
    text.fills = vec![Fill::solid(with(INK, ids[1]))];
    builder.add(text);
    example("card", builder.document, root)
}

/// Every setting of a text, and letters that mean something in code.
fn texts() -> (String, Document, NodeId) {
    let mut builder = Builder::new();
    let layout = padded(Direction::Column, 0.0, [0.0; 4]);
    let root = builder.frame(builder.page, "Texts", (200.0, 300.0), layout);
    let root = builder.add(root);
    let special = "<b> & {name} {{ name }} \"quotes\" \\ $x\nLine 2";
    builder.add(builder.text(root, special, |_| {}));
    builder.add(builder.text(root, "Styled", |content| {
        content.family = "Georgia".to_owned();
        content.italic = true;
        content.underline = true;
        content.line_height = Some(24.0);
        content.letter_spacing = -2.0;
        content.align = TextAlign::Center;
        content.case = TextCase::Upper;
        content.sizing = TextSizing::Fixed;
    }));
    let mut lines = builder.text(root, "Two lines at most", |content| {
        content.max_lines = Some(2);
        content.sizing = TextSizing::AutoHeight;
    });
    lines.sizing[0] = Sizing::Fill;
    builder.add(lines);
    example("texts", builder.document, root)
}

fn grid() -> (String, Document, NodeId) {
    let mut builder = Builder::new();
    let layout = AutoLayout {
        grid: Some(Grid {
            columns: vec![Track::Fixed(80.0), Track::Flexible(1.0), Track::Hug],
            rows: vec![Track::Fixed(40.0)],
            row_gap: 4.0,
        }),
        ..padded(Direction::Row, 8.0, [10.0; 4])
    };
    let root = builder.frame(builder.page, "Grid", (300.0, 200.0), layout);
    let root = builder.add(root);
    for index in 0..3 {
        let rect = Rect::new(0.0, 0.0, 30.0, 20.0);
        let mut cell = Node::rectangle(Parent::Node(root), "Cell", rect, VIOLET);
        if index == 1 {
            cell.sizing = [Sizing::Fill; 2];
            cell.grid = Some(GridPlacement {
                column: 1,
                row: 0,
                column_span: 2,
                row_span: 1,
            });
        }
        builder.add(cell);
    }
    example("grid", builder.document, root)
}

/// Layers without a layout, turned and in a group, and shapes that become pictures.
fn free() -> (String, Document, NodeId) {
    let mut builder = Builder::new();
    let rect = Rect::new(0.0, 0.0, 200.0, 120.0);
    let root = builder.add(Node::frame(builder.page, "Free", rect));
    let inside = Parent::Node(root);
    let rect = Rect::new(10.0, 10.0, 50.0, 30.0);
    let mut turned = Node::rectangle(inside, "Turned", rect, VIOLET);
    turned.transform = turned.transform.with_rotation(30.0);
    turned.strokes = vec![Stroke {
        dashes: Some(Dashes {
            length: 4.0,
            gap: 2.0,
        }),
        ..Stroke::solid(ORANGE, 2.0)
    }];
    builder.add(turned);
    let group = Node::new(inside, "Group", Rect::ZERO, NodeKind::Group);
    let group = Parent::Node(builder.add(group));
    builder.add(Node::rectangle(
        group,
        "Left",
        Rect::new(80.0, 20.0, 90.0, 60.0),
        VIOLET,
    ));
    builder.add(Node::rectangle(
        group,
        "Right",
        Rect::new(95.0, 20.0, 110.0, 60.0),
        INK,
    ));
    let mut path = kurbo::BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((20.0, 10.0));
    let outline = Outline {
        path,
        size: Size::new(20.0, 10.0),
        fill_rule: FillRule::NonZero,
    };
    for x in [130.0, 160.0] {
        let kind = NodeKind::Path(outline.clone());
        let mut line = Node::new(inside, "Icon", Rect::new(x, 20.0, x + 20.0, 30.0), kind);
        line.strokes = vec![Stroke::solid(INK, 2.0)];
        builder.add(line);
    }
    let mut hidden = Node::rectangle(inside, "Hidden", rect, INK);
    hidden.visible = false;
    builder.add(hidden);
    example("free", builder.document, root)
}

/// Gradients, effects, and what code cannot say.
fn looks() -> (String, Document, NodeId) {
    let mut builder = Builder::new();
    let layout = padded(Direction::Row, 4.0, [0.0; 4]);
    let root = builder.frame(builder.page, "Looks", (300.0, 60.0), layout);
    let root = builder.add(root);
    let stops = vec![
        GradientStop {
            offset: 0.0,
            color: VIOLET,
        },
        GradientStop {
            offset: 1.0,
            color: ORANGE,
        },
    ];
    for kind in [
        GradientKind::Linear,
        GradientKind::Radial,
        GradientKind::Angular,
    ] {
        let rect = Rect::new(0.0, 0.0, 60.0, 40.0);
        let mut node = Node::rectangle(Parent::Node(root), format!("{kind:?}"), rect, WHITE);
        node.fills.push(Fill {
            paint: Paint::Gradient(Gradient::new(kind, stops.clone())),
            opacity: 0.5,
            ..Fill::solid(WHITE)
        });
        node.opacity = 0.8;
        builder.add(node);
    }
    let size = Size::new(60.0, 40.0).to_rect();
    let mut noisy = Node::rectangle(Parent::Node(root), "Noisy", size, ORANGE);
    noisy.corner_radii = [8.0, 8.0, 0.0, 0.0];
    noisy.strokes = vec![Stroke {
        sides: Some([0.0, 0.0, 2.0, 0.0]),
        ..Stroke::border(INK, 1.0)
    }];
    noisy.effects = vec![Effect::new(EffectKind::Noise(Noise {
        size: 2.0,
        density: 0.5,
        color: INK,
    }))];
    builder.add(noisy);
    example("looks", builder.document, root)
}

/// Three instances of a row: one with other values, one without a layer, and one with
/// another color, for which there is no parameter.
fn components() -> (String, Document, NodeId) {
    let mut builder = Builder::new();
    let layout = padded(Direction::Row, 8.0, [8.0; 4]);
    let mut row = builder.frame(builder.page, "Row", (200.0, 40.0), layout);
    let title = PropertyValue::Text("Title".to_owned());
    let property = Property {
        id: builder.document.reserve_property_id(),
        name: "Main title".to_owned(),
        default: title,
        preferred: vec![],
    };
    let title = property.id;
    row.component = Some(Component {
        properties: vec![property],
        ..Component::default()
    });
    let row = builder.add(row);
    let mut label = builder.text(row, "Title", |_| {});
    label.links.insert(PropertyKind::Text, title);
    builder.add(label);
    let detail = builder.text(row, "Detail", |_| {});
    let detail = builder.add(detail);

    let layout = padded(Direction::Column, 0.0, [0.0; 4]);
    let list = builder.frame(builder.page, "List", (200.0, 200.0), layout);
    let list = builder.add(list);
    let special = "<b> {x} {{ x }} \"y\" \\ $z".to_owned();
    let fills = vec![Fill::solid(ORANGE)];
    for change in [
        Prop::Value(title, PropertyValue::Text(special)),
        Prop::Visible(false),
        Prop::Fills(fills),
    ] {
        let kind = NodeKind::Instance(Instance::new(row));
        let rect = Rect::new(0.0, 0.0, 200.0, 40.0);
        let mut instance = Node::new(Parent::Node(list), "Row", rect, kind);
        let path = match change {
            Prop::Visible(_) => vec![detail],
            _ => vec![],
        };
        instance.change(&path, change);
        builder.add(instance);
    }
    example("components", builder.document.resolved(), list)
}

#[test]
fn code_stays_the_same() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/code");
    let fonts = Fonts::new();
    let mut different = vec![];
    for (name, document, root) in [card(), texts(), grid(), free(), looks(), components()] {
        let document = draftnook_scene::laid_out(&document, &fonts);
        for (language, title) in Language::ALL {
            let code = code(&document, root, &fonts, language).unwrap();
            let file = folder.join(format!(
                "{name}.{}.txt",
                title.to_lowercase().replace(' ', "-")
            ));
            if std::env::var_os("UPDATE_REFERENCE").is_some() {
                std::fs::write(&file, &code.text).unwrap();
            }
            // Git can change the ends of lines on Windows.
            let saved = std::fs::read_to_string(&file).unwrap_or_default();
            if saved.replace('\r', "") != code.text {
                different.push(format!("{}:\n{}", file.display(), code.text));
            }
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
}

#[test]
fn every_language_knows_tabular_numbers() {
    let mut builder = Builder::new();
    let layout = padded(Direction::Column, 0.0, [0.0; 4]);
    let root = builder.frame(builder.page, "Total", (200.0, 300.0), layout);
    let root = builder.add(root);
    builder.add(builder.text(root, "19.99", |content| content.tabular_numbers = true));
    let fonts = Fonts::new();
    let document = draftnook_scene::laid_out(&builder.document, &fonts);
    for (language, title) in Language::ALL {
        let words = match language {
            Language::SwiftUi => ".monospacedDigit()",
            Language::Compose => "fontFeatureSettings = \"tnum\"",
            Language::Flutter => "fontFeatures: [FontFeature.tabularFigures()]",
            _ => "tabular-nums",
        };
        let code = code(&document, root, &fonts, language).unwrap();
        assert!(code.text.contains(words), "{title}: {}", code.text);
        assert!(!code.text.contains("[tabular"), "{title}: {}", code.text);
    }
}

#[test]
fn equal_pictures_share_a_file() {
    let (_, document, root) = free();
    let code = code(&document, root, &Fonts::new(), Language::Html).unwrap();
    let names: Vec<_> = code
        .pictures
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(names, ["icon.svg"]);
    assert_eq!(code.text.matches("src=\"icon.svg\"").count(), 2);
}

#[test]
fn notes_stay_in_the_document() {
    let (_, mut document, root) = card();
    let note = Annotation {
        text: "SECRET".to_owned(),
        link: "https://example.com/SECRET".to_owned(),
        ..Annotation::default()
    };
    let op = Op::Set {
        node: root,
        prop: Prop::Annotations(vec![note]),
    };
    History::default().commit(&mut document, vec![op]).unwrap();
    let fonts = Fonts::new();
    for (language, _) in Language::ALL {
        let code = code(&document, root, &fonts, language).unwrap();
        assert!(!code.text.contains("SECRET"));
    }
    let scene = draftnook_scene::build_layers(&document, &[root], &fonts);
    for format in [ExportFormat::Svg { text: true }, ExportFormat::Pdf] {
        let setting = ExportSetting {
            format,
            ..ExportSetting::new(1.0)
        };
        let file = draftnook_export::file(std::slice::from_ref(&scene), &setting, &fonts).unwrap();
        assert!(!String::from_utf8_lossy(&file.bytes).contains("SECRET"));
    }
}

#[test]
fn mask_fade_exports_css_tailwind_and_svg() {
    use draftnook_doc::{FadeStop, MaskFade};

    let mut builder = Builder::new();
    let mut banner = Node::rectangle(
        builder.page,
        "Banner",
        Rect::from_origin_size((0.0, 0.0), (400.0, 200.0)),
        VIOLET,
    );
    banner.effects = vec![Effect::new(EffectKind::MaskFade(MaskFade {
        x: vec![
            FadeStop::new(0.05, 0.0),
            FadeStop::new(0.45, 1.0),
            FadeStop::new(0.55, 1.0),
            FadeStop::new(0.95, 0.0),
        ],
        y: vec![FadeStop::new(0.45, 1.0), FadeStop::new(0.95, 0.0)],
    }))];
    let banner = builder.add(banner);
    let fonts = Fonts::new();
    let document = draftnook_scene::laid_out(&builder.document, &fonts);

    let css = code(&document, banner, &fonts, Language::Css).unwrap();
    assert!(
        css.text.contains(
            "mask-image: linear-gradient(to right, transparent 5%, black 45%, black 55%, transparent 95%), linear-gradient(to bottom, black 45%, transparent 95%);"
        ),
        "unexpected CSS:\n{}",
        css.text
    );
    assert!(
        css.text.contains("mask-composite: intersect;"),
        "expected mask-composite in CSS:\n{}",
        css.text
    );

    let tw = code(&document, banner, &fonts, Language::Tailwind).unwrap();
    assert!(
        tw.text
            .contains("mask-x-from-55% mask-x-to-95% mask-b-from-45% mask-b-to-95%"),
        "unexpected Tailwind:\n{}",
        tw.text
    );
    assert!(
        !tw.text.contains("mask-intersect"),
        "redundant mask-intersect in Tailwind:\n{}",
        tw.text
    );

    let scene = draftnook_scene::build_layers(&document, &[banner], &fonts);
    let setting = ExportSetting {
        format: ExportFormat::Svg { text: true },
        ..ExportSetting::new(1.0)
    };
    let file = draftnook_export::file(std::slice::from_ref(&scene), &setting, &fonts).unwrap();
    assert!(
        file.notes
            .iter()
            .any(|note| *note == "layers with a mask fade are pictures"),
        "expected SVG rasterization note, got {:?}",
        file.notes
    );
}
