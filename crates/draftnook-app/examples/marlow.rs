//! Draws the example file `examples/marlow.dnk`: four screens of a small bank, made of
//! variables, styles, components and auto layout.
//!
//! Run it with `cargo run -p draftnook-app --example marlow`. It replaces the file.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::Path;

use draftnook_doc::kurbo::{Affine, BezPath, Rect, Shape, Size, Vec2};
use draftnook_doc::{
    Action, Align, AutoLayout, BindTarget, Branch, Collection, Color, Component, Constraint,
    Device, Direction, Document, Easing, Effect, EffectKind, Fill, FillRule, Flow, Gap, Gradient,
    GradientKind, GradientStop, Instance, Interaction, LineCap, LineJoin, Mode, ModeId, Modes,
    Node, NodeId, NodeKind, Op, Outline, Overlay, OverlayPlace, PageProp, Paint, Parent, Prop,
    Property, PropertyKind, PropertyValue, Scroll, Shadow, Side, Sizing, Stroke, Style, StyleKind,
    TextContent, TextSizing, Transition, TransitionKind, Trigger, Variable, VariableKind,
    VariableValue, Variant,
};
use draftnook_text::Fonts;

const HUG: [Sizing; 2] = [Sizing::Hug; 2];
const WIDE: [Sizing; 2] = [Sizing::Fill, Sizing::Hug];
const FULL: [Sizing; 2] = [Sizing::Fill; 2];
const FIXED: [Sizing; 2] = [Sizing::Fixed; 2];
const SCREEN: Size = Size::new(390.0, 844.0);

/// Name, value. Layers never use these directly.
const PRIMITIVES: [(&str, u32); 14] = [
    ("white", 0xFFFFFF),
    ("ink/950", 0x0B0C18),
    ("ink/900", 0x15172A),
    ("ink/700", 0x282B4A),
    ("ink/500", 0x5F6280),
    ("ink/300", 0xA6A9C8),
    ("ink/50", 0xF4F5FC),
    ("indigo/600", 0x4A55E2),
    ("indigo/300", 0x9AA3FF),
    ("indigo/100", 0xE7E9FE),
    ("violet/500", 0x9560F0),
    ("green/700", 0x0B7A55),
    ("green/300", 0x62DBAC),
    ("green/100", 0xD8F6E9),
];

/// Name, the primitive for Light, and the one for Dark.
const THEME: [(&str, &str, &str); 10] = [
    ("surface/page", "ink/50", "ink/950"),
    ("surface/card", "white", "ink/900"),
    ("surface/tile", "indigo/100", "ink/700"),
    ("text/primary", "ink/900", "white"),
    ("text/muted", "ink/500", "ink/300"),
    ("text/on accent", "white", "white"),
    ("accent/fill", "indigo/600", "indigo/600"),
    ("accent/text", "indigo/600", "indigo/300"),
    ("accent/end", "violet/500", "violet/500"),
    ("positive/text", "green/700", "green/300"),
];

/// Name, size, weight.
const TEXT_STYLES: [(&str, f64, u16); 7] = [
    ("Display", 34.0, 700),
    ("Title", 24.0, 700),
    ("Heading", 18.0, 600),
    ("Body", 15.0, 400),
    ("Body strong", 15.0, 600),
    ("Small", 13.0, 400),
    ("Small strong", 13.0, 600),
];

/// Simple line icons of our own, in a square with the side 24.
const ICONS: [(&str, &str); 19] = [
    ("send", "M7 17 L17 7 M9 7 H17 V15"),
    ("request", "M17 7 L7 17 M7 9 V17 H15"),
    (
        "swap",
        "M4 8 H19 M15 4 L19 8 L15 12 M20 16 H5 M9 12 L5 16 L9 20",
    ),
    ("more", "M5 12 H5.1 M12 12 H12.1 M19 12 H19.1"),
    (
        "bell",
        "M6 16 V11 C6 3 18 3 18 11 V16 L20 18 H4 Z M10 21 H14",
    ),
    ("back", "M15 5 L8 12 L15 19"),
    ("next", "M9 5 L16 12 L9 19"),
    ("home", "M4 11 L12 4 L20 11 V20 H4 Z M10 20 V14 H14 V20"),
    ("card", "M3 6 H21 V18 H3 Z M3 10 H21 M6 15 H10"),
    ("chart", "M5 20 V13 M12 20 V4 M19 20 V9"),
    (
        "person",
        "M8 8 C8 2.7 16 2.7 16 8 C16 13.3 8 13.3 8 8 Z M4 21 C4 14 20 14 20 21",
    ),
    (
        "cup",
        "M5 8 H16 V15 C16 20 5 20 5 15 Z M16 10 H20 V14 H16 M8 3 V5 M13 3 V5",
    ),
    ("basket", "M4 9 H20 L18 20 H6 Z M8 9 L11 4 M16 9 L13 4"),
    ("bus", "M5 4 H19 V17 H5 Z M5 11 H19 M8 17 V20 M16 17 V20"),
    (
        "moon",
        "M19 15 C12 18 6 11 10 4 C2 7 3 20 12 20 C15 20 18 18 19 15 Z",
    ),
    (
        "shield",
        "M12 3 L19 6 V12 C19 17 15 20 12 21 C9 20 5 17 5 12 V6 Z M9 12 L11 14 L15 10",
    ),
    (
        "bank",
        "M4 9 L12 4 L20 9 Z M6 12 V17 M12 12 V17 M18 12 V17 M4 20 H20",
    ),
    (
        "help",
        "M12 21 C24 21 24 3 12 3 C0 3 0 21 12 21 Z M9.5 9 C10 6 15 7 14 10 C13.5 11.5 12 11.5 12 13.5 M12 17 H12.1",
    ),
    (
        "coin",
        "M12 21 C24 21 24 3 12 3 C0 3 0 21 12 21 Z M15 9 C14 7 9 7 9 10 C9 13 15 11 15 14 C15 17 10 17 9 15 M12 5.5 V18.5",
    ),
];

struct Drawing {
    document: Document,
    fonts: Fonts,
    colors: BTreeMap<&'static str, Color>,
    /// By name. For icons, this is the component.
    components: BTreeMap<&'static str, NodeId>,
    dark: Modes,
}

fn main() {
    let mut drawing = Drawing::new();
    drawing.styles();
    drawing.components();
    drawing.welcome();
    drawing.home();
    drawing.spending();
    drawing.settings();
    drawing.prototype();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/marlow.dnk");
    let thumbnail = draftnook_export::thumbnail(&drawing.document, &drawing.fonts);
    draftnook_file::save(&drawing.document, thumbnail.as_deref(), &path).unwrap();
}

fn frame(name: &str, direction: Direction, gap: f64, padding: [f64; 4]) -> Node {
    let mut node = Node::frame(any(), name, Rect::new(0.0, 0.0, 10.0, 10.0));
    node.kind = NodeKind::Frame { clip: false };
    node.fills = vec![];
    let mut layout = AutoLayout::new(direction);
    layout.gap = Gap::Fixed(gap);
    layout.padding = padding;
    if direction == Direction::Row {
        layout.align.vertical = Align::Center;
    }
    node.layout = Some(layout);
    node.sizing = HUG;
    node
}

fn row(name: &str, gap: f64, padding: [f64; 4]) -> Node {
    frame(name, Direction::Row, gap, padding)
}

fn column(name: &str, gap: f64, padding: [f64; 4]) -> Node {
    frame(name, Direction::Column, gap, padding)
}

/// The first and the last child touch the sides.
fn spread(mut node: Node) -> Node {
    node.layout.as_mut().unwrap().gap = Gap::Auto;
    node
}

fn centered(mut node: Node) -> Node {
    let align = &mut node.layout.as_mut().unwrap().align;
    align.horizontal = Align::Center;
    align.vertical = Align::Center;
    node
}

fn sized(mut node: Node, sizing: [Sizing; 2]) -> Node {
    node.sizing = sizing;
    node
}

fn fixed(mut node: Node, width: f64, height: f64) -> Node {
    node.size = Size::new(width, height);
    node.sizing = FIXED;
    node
}

fn rounded(mut node: Node, radius: f64) -> Node {
    node.corner_radii = [radius; 4];
    node
}

fn filled(mut node: Node, color: Color) -> Node {
    node.fills = vec![Fill::solid(color)];
    node
}

/// Where the layer stays when its frame gets wider.
fn pinned(node: Node, x: Constraint) -> Node {
    let constraints = [x, Constraint::Start];
    Node {
        constraints,
        ..node
    }
}

fn at(mut node: Node, x: f64, y: f64) -> Node {
    node.transform.position = (x, y).into();
    node
}

fn shape(name: &str, kind: NodeKind, width: f64, height: f64, color: Color) -> Node {
    Node::shape(any(), name, Size::new(width, height).to_rect(), color, kind)
}

/// `Drawing::add` replaces it.
fn any() -> Parent {
    Parent::Page(draftnook_doc::PageId::REMOVED)
}

fn line(name: &str, svg: &str, size: Size, color: Color, width: f64) -> Node {
    let outline = Outline {
        path: BezPath::from_svg(svg).unwrap(),
        size,
        fill_rule: FillRule::NonZero,
    };
    let mut node = Node::new(any(), name, size.to_rect(), NodeKind::Path(outline));
    let mut stroke = Stroke::solid(color, width);
    stroke.cap = LineCap::Round;
    stroke.join = LineJoin::Round;
    node.strokes = vec![stroke];
    node
}

fn stops(from: Color, to: Color) -> Vec<GradientStop> {
    let stops = [(0.0, from), (1.0, to)];
    stops
        .map(|(offset, color)| GradientStop { offset, color })
        .into()
}

fn gradient(from: Color, to: Color) -> Fill {
    Fill {
        paint: Paint::Gradient(Gradient::new(GradientKind::Linear, stops(from, to))),
        ..Fill::solid(from)
    }
}

impl Drawing {
    fn new() -> Self {
        let mut document = Document::new();
        for name in ["Mobile", "Components"] {
            document.add_page(name);
        }
        let mut mode = |name: &str| Mode {
            id: document.reserve_mode_id(),
            name: name.to_owned(),
        };
        let [value, light, dark] = ["Value", "Light", "Dark"].map(&mut mode);
        let mut variable = |name: &str, values: &[(ModeId, VariableValue)]| Variable {
            id: document.reserve_variable_id(),
            name: name.to_owned(),
            kind: VariableKind::Color,
            values: values.iter().cloned().collect(),
        };
        let primitives = PRIMITIVES.map(|(name, hex)| {
            variable(name, &[(value.id, VariableValue::Color(Color::hex(hex)))])
        });
        let alias = |name: &str| {
            let target = primitives.iter().find(|all| all.name == name);
            VariableValue::Alias(target.unwrap().id)
        };
        let theme = THEME.map(|(name, on_light, on_dark)| {
            let values = [(light.id, alias(on_light)), (dark.id, alias(on_dark))];
            variable(name, &values)
        });
        let ids = theme.each_ref().map(|variable| variable.id);
        let theme = Collection {
            id: document.reserve_collection_id(),
            name: "Theme".to_owned(),
            modes: vec![light, dark.clone()],
            variables: theme.into(),
        };
        let dark = Modes::from([(theme.id, dark.id)]);
        let primitives = Collection {
            id: document.reserve_collection_id(),
            name: "Primitives".to_owned(),
            modes: vec![value],
            variables: primitives.into(),
        };
        let op = Op::SetCollections(vec![theme, primitives]);
        document.apply(op).unwrap();
        let color = |((name, ..), id): (&(&'static str, _, _), _)| {
            let value = document.variable_value(id, &Modes::new());
            let Some(VariableValue::Color(color)) = value else {
                panic!("{name} is not a color");
            };
            let variable = Some(id);
            (*name, Color { variable, ..*color })
        };
        let colors = THEME.iter().zip(ids).map(color).collect();
        Self {
            colors,
            document,
            fonts: Fonts::new(),
            components: BTreeMap::new(),
            dark,
        }
    }

    fn styles(&mut self) {
        let [accent, end] = ["accent/fill", "accent/end"].map(|name| self.colors[name]);
        let shadow = Shadow {
            offset: Vec2::new(0.0, 8.0),
            blur: 24.0,
            spread: 0.0,
            color: Color::hex(0x15172A).with_alpha(0.1),
        };
        let sample = |change: &dyn Fn(&mut Node)| {
            let mut node = shape("Style", NodeKind::Rectangle, 1.0, 1.0, accent);
            change(&mut node);
            node
        };
        let mut styles = vec![
            (
                "Accent",
                StyleKind::Fills,
                sample(&|node| node.fills = vec![gradient(accent, end)]),
            ),
            (
                "Card",
                StyleKind::Effects,
                sample(&|node| node.effects = vec![Effect::new(EffectKind::DropShadow(shadow))]),
            ),
        ];
        for (name, size, weight) in TEXT_STYLES {
            let content = TextContent {
                size,
                weight,
                letter_spacing: if size > 20.0 { -2.0 } else { 0.0 },
                ..TextContent::new("")
            };
            let text = sample(&|node| node.kind = NodeKind::Text(content.clone()));
            styles.push((name, StyleKind::Text, text));
        }
        let styles = styles.into_iter().map(|(name, kind, node)| Style {
            id: self.document.reserve_style_id(),
            name: name.to_owned(),
            value: kind.value(&node).unwrap(),
        });
        let styles = styles.collect();
        self.document.apply(Op::SetStyles(styles)).unwrap();
    }

    fn styled(&self, node: Node, name: &str) -> Node {
        let mut styles = self.document.styles().iter();
        let style = styles.find(|style| style.name == name).unwrap();
        let node = node.with(style.value.prop(&node).unwrap());
        node.with(Prop::Style(style.value.kind(), Some(style.id)))
    }

    fn text(&self, words: &str, style: &str, color: &str) -> Node {
        let kind = NodeKind::Text(TextContent::new(words));
        let node = shape(words, kind, 0.0, 0.0, self.colors[color]);
        let mut node = self.styled(node, style);
        if let NodeKind::Text(content) = &node.kind {
            node.size = self.fonts.layout(content, Size::ZERO).size;
        }
        node
    }

    /// Breaks its lines at the width of its frame.
    fn paragraph(&self, words: &str, style: &str, color: &str) -> Node {
        let mut node = self.text(words, style, color);
        if let NodeKind::Text(content) = &mut node.kind {
            content.sizing = TextSizing::AutoHeight;
        }
        sized(node, WIDE)
    }

    fn add(&mut self, parent: NodeId, node: Node) -> NodeId {
        let parent = Parent::Node(parent);
        self.document.add_node(Node { parent, ..node }).unwrap()
    }

    fn component(&mut self, name: &'static str, x: f64, y: f64, node: Node) -> NodeId {
        let node = Node {
            parent: Parent::Page(self.document.pages()[1].id),
            name: name.to_owned(),
            component: Some(Component::default()),
            ..at(node, x, y)
        };
        let id = self.document.add_node(node).unwrap();
        self.components.insert(name, id);
        id
    }

    fn instance(&self, component: &str, sizing: [Sizing; 2]) -> Node {
        self.instance_of(self.components[component], component, sizing)
    }

    fn instance_of(&self, id: NodeId, name: &str, sizing: [Sizing; 2]) -> Node {
        let original = self.document.node(id).unwrap();
        let kind = NodeKind::Instance(Instance::new(id));
        let rect = original.size.to_rect();
        let mut node = Node::new(any(), name, rect, kind);
        if sizing != original.sizing {
            node.change(&[], Prop::Sizing(sizing));
        }
        node
    }

    fn icon(&self, name: &str) -> Node {
        self.instance(name, FIXED)
    }

    /// The layer with this name inside of a component, for an override.
    fn part(&self, component: &str, name: &str) -> NodeId {
        let mut ids = self
            .document
            .with_descendants(self.components[component])
            .into_iter();
        ids.find(|id| self.document.node(*id).unwrap().name == name)
            .unwrap()
    }

    fn set_text(&self, node: &mut Node, component: &str, part: &str, words: &str) {
        let path = [self.part(component, part)];
        node.change(&path, Prop::Text(words.to_owned()));
    }

    fn set_color(&self, node: &mut Node, component: &str, part: &str, color: &str) {
        let path = [self.part(component, part)];
        let fills = vec![Fill::solid(self.colors[color])];
        node.change(&path, Prop::Fills(fills));
    }

    fn set_icon(&self, node: &mut Node, component: &str, icon: &str) {
        let path = [self.part(component, "Icon")];
        let old = self.document.node(path[0]).unwrap().instance().unwrap();
        let new = self.components[icon];
        self.document
            .swap_component(node, &path, old.component, new);
    }

    fn components(&mut self) {
        let accent = self.colors["accent/text"];
        for (index, (name, svg)) in ICONS.into_iter().enumerate() {
            let mut icon = fixed(column(name, 0.0, [0.0; 4]), 24.0, 24.0);
            icon.layout = None;
            let x = (index % 10) as f64 * 48.0;
            let y = (index / 10) as f64 * 48.0;
            let icon = self.component(name, x, y, icon);
            let bounds = BezPath::from_svg(svg).unwrap().bounding_box();
            let path =
                Affine::translate(-bounds.origin().to_vec2()) * BezPath::from_svg(svg).unwrap();
            let line = line("Line", &path.to_svg(), bounds.size(), accent, 1.75);
            self.add(icon, at(line, bounds.x0, bounds.y0));
        }

        let [card, tile, page] =
            ["surface/card", "surface/tile", "surface/page"].map(|name| self.colors[name]);
        self.buttons();

        let action = centered(column("Action", 8.0, [0.0; 4]));
        let action = self.component("Action", 160.0, 140.0, action);
        let square = centered(fixed(row("Tile", 0.0, [0.0; 4]), 64.0, 64.0));
        let square = self.styled(rounded(filled(square, card), 20.0), "Card");
        let square = self.add(action, square);
        self.add(
            square,
            Node {
                name: "Icon".into(),
                ..self.icon("send")
            },
        );
        self.add(action, self.text("Label", "Small strong", "text/primary"));

        let item = fixed(row("Row", 12.0, [12.0, 16.0, 12.0, 16.0]), 350.0, 64.0);
        let item = sized(item, [Sizing::Fixed, Sizing::Hug]);
        let item = self.component("Row", 280.0, 140.0, item);
        let square = centered(fixed(row("Tile", 0.0, [0.0; 4]), 40.0, 40.0));
        let square = self.add(item, rounded(filled(square, tile), 12.0));
        self.add(
            square,
            Node {
                name: "Icon".into(),
                ..self.icon("cup")
            },
        );
        let labels = self.add(item, sized(column("Labels", 2.0, [0.0; 4]), WIDE));
        for (name, style, color) in [
            ("Title", "Body strong", "text/primary"),
            ("Detail", "Small", "text/muted"),
        ] {
            self.add(labels, self.text(name, style, color));
        }
        self.add(item, self.text("Value", "Body strong", "text/primary"));

        let tab = centered(column("Tab", 4.0, [0.0; 4]));
        let tab = self.component("Tab", 680.0, 140.0, tab);
        self.add(
            tab,
            Node {
                name: "Icon".into(),
                ..self.icon("home")
            },
        );
        self.add(tab, self.text("Label", "Small strong", "text/muted"));

        let bar = fixed(row("Tab bar", 0.0, [12.0, 32.0, 28.0, 32.0]), 390.0, 84.0);
        let bar = spread(sized(filled(bar, card), [Sizing::Fixed, Sizing::Hug]));
        let bar = self.component("Tab bar", 0.0, 260.0, bar);
        for (name, icon) in [
            ("Home", "home"),
            ("Cards", "card"),
            ("Insights", "chart"),
            ("Profile", "person"),
        ] {
            let mut tab = Node {
                name: name.into(),
                ..self.instance("Tab", HUG)
            };
            self.set_text(&mut tab, "Tab", "Label", name);
            self.set_icon(&mut tab, "Tab", icon);
            self.add(bar, tab);
        }

        let status = fixed(row("Status bar", 0.0, [16.0, 28.0, 8.0, 28.0]), 390.0, 44.0);
        let status = spread(sized(status, [Sizing::Fixed, Sizing::Hug]));
        let status = self.component("Status bar", 440.0, 260.0, status);
        self.add(status, self.text("9:41", "Body strong", "text/primary"));
        let ink = self.colors["text/primary"];
        let battery = shape("Battery", NodeKind::Rectangle, 24.0, 12.0, ink);
        self.add(status, rounded(battery, 4.0));

        self.switch();

        let avatar = centered(fixed(row("Avatar", 0.0, [0.0; 4]), 44.0, 44.0));
        let avatar = self.styled(rounded(avatar, 22.0), "Accent");
        let avatar = self.component("Avatar", 780.0, 140.0, avatar);
        self.add(avatar, self.text("RB", "Body strong", "text/on accent"));

        let round = centered(fixed(row("Round button", 0.0, [0.0; 4]), 44.0, 44.0));
        let round = self.styled(rounded(filled(round, card), 22.0), "Card");
        let round = self.component("Round button", 0.0, 400.0, round);
        self.add(
            round,
            Node {
                name: "Icon".into(),
                ..self.icon("bell")
            },
        );
        let components = self.document.pages()[1].id;
        let prop = PageProp::Background(page);
        let op = Op::SetPage {
            page: components,
            prop,
        };
        self.document.apply(op).unwrap();
    }

    /// A click changes it, and its knob moves to the other side.
    fn switch(&mut self) {
        let set = self.component(
            "Switches",
            880.0,
            130.0,
            frame("Switch", Direction::Column, 10.0, [10.0; 4]),
        );
        for prop in [
            Prop::Name("Switch".to_owned()),
            Prop::Component(None),
            Prop::ComponentSet(Some(Component::default())),
        ] {
            self.document.apply(Op::Set { node: set, prop }).unwrap();
        }
        let knob = self.colors["text/on accent"];
        let variants = [
            ("State=On", "accent/fill", Align::End),
            ("State=Off", "text/muted", Align::Start),
        ];
        let [on, off] = variants.map(|(name, color, side)| {
            let variant = rounded(row(name, 0.0, [3.0; 4]), 15.0);
            let mut variant = fixed(filled(variant, self.colors[color]), 48.0, 28.0);
            variant.layout.as_mut().unwrap().align.horizontal = side;
            variant.component = Some(Component::default());
            let variant = self.add(set, variant);
            self.add(
                variant,
                shape("Knob", NodeKind::FULL_ELLIPSE, 22.0, 22.0, knob),
            );
            variant
        });
        for (variant, target) in [(on, off), (off, on)] {
            let action = Action::ChangeTo {
                target: Some(target),
                transition: Transition {
                    kind: TransitionKind::Smart,
                    ..Transition::default()
                },
            };
            self.on_click(variant, action);
        }
        self.components.insert("Switch", on);
    }

    /// A set with 3 sizes and 2 types. All of them have the same three properties.
    fn buttons(&mut self) {
        let set = frame("Button", Direction::Column, 16.0, [20.0; 4]);
        let set = self.component("Button", 0.0, 480.0, set);
        let mut define = |name: &str, default| {
            let id = self.document.reserve_property_id();
            let name = name.to_owned();
            Property {
                id,
                name,
                default,
                preferred: vec![],
            }
        };
        let icon = self.components["send"];
        let properties = vec![
            define("Label", PropertyValue::Text("Label".to_owned())),
            define("Show icon", PropertyValue::Visible(false)),
            define("Icon", PropertyValue::Component(icon)),
        ];
        let [label, show, icon] = [0, 1, 2].map(|index: usize| properties[index].id);
        let component = Component {
            properties,
            description: "For actions. One Primary button on each screen.".to_owned(),
            link: String::new(),
        };
        for prop in [Prop::Component(None), Prop::ComponentSet(Some(component))] {
            self.document.apply(Op::Set { node: set, prop }).unwrap();
        }
        let sizes = [
            ("Large", 16.0, 24.0, "Body strong"),
            ("Medium", 12.0, 20.0, "Body strong"),
            ("Small", 8.0, 14.0, "Small strong"),
        ];
        let types = [
            ("Primary", Some("accent/fill"), "text/on accent"),
            ("Secondary", None, "accent/text"),
        ];
        for (size, y, x, style) in sizes {
            for (kind, fill, ink) in types {
                let button = centered(row("", 8.0, [y, x, y, x]));
                let mut button = rounded(button, 16.0);
                button.fills = fill
                    .map(|fill| Fill::solid(self.colors[fill]))
                    .into_iter()
                    .collect();
                button.name = format!("Size={size}, Type={kind}");
                button.component = Some(Component::default());
                let button = self.add(set, button);
                let mut picture = self.icon("send");
                picture.name = "Icon".to_owned();
                picture.links = [
                    (PropertyKind::Visible, show),
                    (PropertyKind::Component, icon),
                ]
                .into();
                let line = self.part("send", "Line");
                let color = Fill::solid(self.colors[ink]);
                picture.change(
                    &[line],
                    Prop::Strokes(vec![Stroke {
                        fill: color,
                        ..self.document.node(line).unwrap().strokes[0].clone()
                    }]),
                );
                self.add(button, picture);
                let mut words = self.text("Label", style, ink);
                words.links = [(PropertyKind::Text, label)].into();
                self.add(button, words);
            }
        }
    }

    fn button(&self, size: &str, kind: &str, label: &str) -> Node {
        let set = self.components["Button"];
        let variants = self.document.variants(set);
        let is_it = |(_, pairs): &&(NodeId, Variant)| pairs[0].1 == size && pairs[1].1 == kind;
        let (id, _) = variants.iter().find(is_it).unwrap();
        let mut node = self.instance_of(*id, "Button", WIDE);
        let property = self.document.properties(*id)[0].id;
        let value = PropertyValue::Text(label.to_owned());
        node.change(&[], Prop::Value(property, value));
        node
    }

    fn screen(&mut self, name: &str, index: usize) -> NodeId {
        let node = fixed(column(name, 0.0, [0.0; 4]), SCREEN.width, SCREEN.height);
        let node = rounded(filled(node, self.colors["surface/page"]), 36.0);
        let node = Node {
            parent: Parent::Page(self.document.pages()[0].id),
            kind: NodeKind::Frame { clip: true },
            ..at(node, index as f64 * 500.0, 0.0)
        };
        self.document.add_node(node).unwrap()
    }

    /// Everything between the status bar and the tab bar.
    fn body(&mut self, screen: NodeId, gap: f64) -> NodeId {
        self.add(screen, self.instance("Status bar", WIDE));
        self.add(
            screen,
            sized(column("Body", gap, [12.0, 20.0, 0.0, 20.0]), FULL),
        )
    }

    fn tab_bar(&mut self, screen: NodeId, active: &str) {
        let mut bar = self.instance("Tab bar", WIDE);
        let tab = self.part("Tab bar", active);
        let label = [tab, self.part("Tab", "Label")];
        let fills = vec![Fill::solid(self.colors["accent/text"])];
        bar.change(&label, Prop::Fills(fills));
        self.add(screen, bar);
    }

    fn card(&mut self, parent: NodeId, name: &str, gap: f64, padding: f64) -> NodeId {
        let node = sized(column(name, gap, [padding; 4]), WIDE);
        let node = rounded(filled(node, self.colors["surface/card"]), 20.0);
        self.add(parent, self.styled(node, "Card"))
    }

    /// `icon`, title, detail, value.
    fn item(&mut self, parent: NodeId, [icon, title, detail, value]: [&str; 4]) {
        let mut row = Node {
            name: title.into(),
            ..self.instance("Row", WIDE)
        };
        self.set_icon(&mut row, "Row", icon);
        for (part, words) in [("Title", title), ("Detail", detail), ("Value", value)] {
            match words.is_empty() {
                true => row.change(&[self.part("Row", part)], Prop::Visible(false)),
                false => self.set_text(&mut row, "Row", part, words),
            }
        }
        if value.starts_with('+') {
            self.set_color(&mut row, "Row", "Value", "positive/text");
        }
        self.add(parent, row);
    }

    fn welcome(&mut self) {
        let screen = self.screen("Welcome", 0);
        let white = self.colors["text/on accent"];
        let clear = |alpha| {
            Color {
                variable: None,
                ..white
            }
            .with_alpha(alpha)
        };
        let hero = fixed(column("Hero", 0.0, [0.0; 4]), 390.0, 440.0);
        let hero = Node {
            layout: None,
            kind: NodeKind::Frame { clip: true },
            corner_radii: [0.0, 0.0, 36.0, 36.0],
            ..self.styled(hero, "Accent")
        };
        let hero = self.add(screen, sized(hero, [Sizing::Fill, Sizing::Fixed]));
        for (x, y, size, side) in [
            (-110.0, -60.0, 320.0, Constraint::Start),
            (250.0, 60.0, 190.0, Constraint::End),
        ] {
            let kind = NodeKind::FULL_ELLIPSE;
            let circle = shape("Circle", kind, size, size, clear(0.1));
            self.add(hero, pinned(at(circle, x, y), side));
        }
        let mut behind = shape(
            "Second card",
            NodeKind::Rectangle,
            260.0,
            160.0,
            clear(0.18),
        );
        behind.transform.rotation = 14.0;
        let behind = at(rounded(behind, 20.0), 84.0, 140.0);
        self.add(hero, pinned(behind, Constraint::Center));

        let ink = Color::hex(0x15172A);
        let mut card = Node::frame(any(), "Bank card", Rect::new(48.0, 160.0, 328.0, 334.0));
        card.fills = vec![gradient(Color::hex(0x34376A), ink)];
        card.transform.rotation = -8.0;
        let card = self.add(
            hero,
            pinned(rounded(self.styled(card, "Card"), 20.0), Constraint::Center),
        );
        let gold = Color::hex(0xF2B457);
        let chip = shape("Chip", NodeKind::Rectangle, 40.0, 30.0, gold);
        self.add(card, at(rounded(chip, 7.0), 24.0, 28.0));
        for (words, style, x, y) in [
            ("Marlow", "Heading", 188.0, 30.0),
            ("5106  ••••  ••••  2284", "Body strong", 24.0, 98.0),
            ("ROBIN BECK", "Small", 24.0, 130.0),
        ] {
            self.add(card, at(self.text(words, style, "text/on accent"), x, y));
        }

        let note = row("Note", 10.0, [10.0, 20.0, 10.0, 10.0]);
        let note = rounded(filled(note, self.colors["surface/card"]), 28.0);
        let note = at(self.styled(note, "Card"), 24.0, 364.0);
        let note = self.add(hero, pinned(note, Constraint::Center));
        self.add(note, self.icon("request"));
        let labels = self.add(note, column("Labels", 2.0, [0.0; 4]));
        self.add(
            labels,
            self.text("+ € 180.00", "Small strong", "positive/text"),
        );
        self.add(labels, self.text("From Studio Nord", "Small", "text/muted"));

        let body = sized(column("Body", 12.0, [36.0, 24.0, 28.0, 24.0]), FULL);
        let body = self.add(screen, body);
        self.add(
            body,
            self.text("Your money, at ease.", "Display", "text/primary"),
        );
        let words = "Spend, save and send from one place. Every fee is shown before you pay.";
        self.add(body, self.paragraph(words, "Body", "text/muted"));
        let space = sized(column("Space", 0.0, [0.0; 4]), FULL);
        self.add(body, space);
        self.add(body, self.button("Large", "Primary", "Get started"));
        self.add(
            body,
            self.button("Medium", "Secondary", "I have an account"),
        );
    }

    fn home(&mut self) {
        let screen = self.screen("Home", 1);
        let body = self.body(screen, 20.0);
        let header = self.add(body, sized(row("Header", 12.0, [0.0; 4]), WIDE));
        self.add(header, self.instance("Avatar", FIXED));
        let labels = self.add(header, sized(column("Labels", 2.0, [0.0; 4]), WIDE));
        self.add(labels, self.text("Good morning,", "Small", "text/muted"));
        self.add(labels, self.text("Robin Beck", "Heading", "text/primary"));
        self.add(header, self.instance("Round button", FIXED));

        let balance = sized(column("Balance", 6.0, [20.0; 4]), WIDE);
        let balance = rounded(self.styled(balance, "Accent"), 24.0);
        let balance = self.add(body, balance);
        let top = self.add(balance, spread(sized(row("Top", 0.0, [0.0; 4]), WIDE)));
        self.add(top, self.text("Total balance", "Small", "text/on accent"));
        let badge = rounded(row("Badge", 0.0, [4.0, 10.0, 4.0, 10.0]), 12.0);
        let badge = self.add(top, filled(badge, Color::hex(0xD8F6E9)));
        let mut trend = self.text("+ 3.1 % this week", "Small strong", "positive/text");
        // The badge is light in both modes.
        trend.fills = vec![Fill::solid(Color::hex(0x0B7A55))];
        self.add(badge, trend);
        self.add(
            balance,
            self.text("€ 9,315.40", "Display", "text/on accent"),
        );
        let white = self.colors["text/on accent"];
        let curve = "M0 44 C30 30 50 56 88 42 C120 30 140 34 170 26 C205 18 225 34 255 14 C275 2 295 4 310 0";
        let size = Size::new(310.0, 50.0);
        let mut chart = line("Chart", curve, size, white, 2.5);
        chart.sizing = [Sizing::Fill, Sizing::Fixed];
        self.add(balance, chart);
        let days = self.add(
            balance,
            spread(sized(row("Days", 0.0, [8.0, 0.0, 0.0, 0.0]), WIDE)),
        );
        for day in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] {
            self.add(days, self.text(day, "Small", "text/on accent"));
        }

        let actions = self.add(body, spread(sized(row("Actions", 0.0, [0.0; 4]), WIDE)));
        for (name, icon) in [
            ("Send", "send"),
            ("Request", "request"),
            ("Swap", "swap"),
            ("More", "more"),
        ] {
            let mut action = Node {
                name: name.into(),
                ..self.instance("Action", HUG)
            };
            self.set_text(&mut action, "Action", "Label", name);
            self.set_icon(&mut action, "Action", icon);
            self.add(actions, action);
        }
        let heading = self.add(body, spread(sized(row("Heading", 0.0, [0.0; 4]), WIDE)));
        self.add(heading, self.text("Recent", "Heading", "text/primary"));
        self.add(heading, self.text("See all", "Small strong", "accent/text"));
        let list = self.card(body, "Payments", 0.0, 0.0);
        self.item(list, ["cup", "Corner Bakery", "Today, 8:12", "− € 6.40"]);
        self.item(list, ["basket", "Green Market", "Yesterday", "− € 48.90"]);
        for payment in [
            ["request", "Studio Nord", "Salary, Monday", "+ € 2,150.00"],
            ["bus", "City Transit", "Monday", "− € 2.80"],
            ["cup", "Noon Coffee", "Sunday", "− € 4.10"],
            ["basket", "Book Corner", "Saturday", "− € 18.00"],
        ] {
            self.item(list, payment);
        }
        for prop in [
            Prop::Kind(NodeKind::Frame { clip: true }),
            Prop::Scroll(Scroll::Vertical),
        ] {
            self.document.apply(Op::Set { node: body, prop }).unwrap();
        }
        self.tab_bar(screen, "Home");
    }

    fn spending(&mut self) {
        let screen = self.screen("Spending", 2);
        let body = self.body(screen, 16.0);
        let header = self.add(body, spread(sized(row("Header", 0.0, [0.0; 4]), WIDE)));
        let mut back = self.instance("Round button", FIXED);
        self.set_icon(&mut back, "Round button", "back");
        self.add(header, back);
        self.add(header, self.text("Spending", "Heading", "text/primary"));
        let mut more = self.instance("Round button", FIXED);
        self.set_icon(&mut more, "Round button", "more");
        self.add(header, more);

        let periods = sized(row("Periods", 4.0, [4.0; 4]), WIDE);
        let periods = rounded(filled(periods, self.colors["surface/tile"]), 14.0);
        let periods = self.add(body, periods);
        for (name, active) in [("Week", true), ("Month", false), ("Year", false)] {
            let period = centered(sized(row(name, 0.0, [8.0, 0.0, 8.0, 0.0]), WIDE));
            let mut period = rounded(period, 10.0);
            if active {
                period = filled(period, self.colors["surface/card"]);
            }
            let period = self.add(periods, period);
            let color = if active { "text/primary" } else { "text/muted" };
            self.add(period, self.text(name, "Small strong", color));
        }
        let total = self.add(body, column("Total", 2.0, [0.0; 4]));
        self.add(total, self.text("Total spent", "Small", "text/muted"));
        self.add(total, self.text("€ 1,204.70", "Display", "text/primary"));
        self.add(
            total,
            self.text("6 % less than last week", "Small strong", "positive/text"),
        );

        let chart = self.card(body, "Chart", 16.0, 16.0);
        let top = self.add(chart, spread(sized(row("Top", 0.0, [0.0; 4]), WIDE)));
        self.add(top, self.text("Each day", "Body strong", "text/primary"));
        self.add(top, self.text("6 to 12 October", "Small", "text/muted"));
        let mut bars = spread(sized(row("Bars", 0.0, [0.0; 4]), WIDE));
        bars.layout.as_mut().unwrap().align.vertical = Align::End;
        let bars = self.add(chart, bars);
        for (day, height) in [
            ("Mon", 24.0),
            ("Tue", 44.0),
            ("Wed", 18.0),
            ("Thu", 104.0),
            ("Fri", 56.0),
            ("Sat", 72.0),
            ("Sun", 32.0),
        ] {
            let column = self.add(bars, centered(column(day, 8.0, [0.0; 4])));
            let tile = self.colors["surface/tile"];
            let bar = shape("Bar", NodeKind::Rectangle, 24.0, height, tile);
            let mut bar = rounded(bar, 6.0);
            if day == "Thu" {
                bar = self.styled(bar, "Accent");
            }
            self.add(column, bar);
            self.add(column, self.text(day, "Small", "text/muted"));
        }
        let list = self.card(body, "Categories", 0.0, 0.0);
        self.item(list, ["basket", "Groceries", "9 payments", "€ 412.30"]);
        self.item(list, ["bus", "Transport", "6 payments", "€ 188.00"]);
        self.item(list, ["cup", "Eating out", "5 payments", "€ 96.20"]);
        self.tab_bar(screen, "Insights");
    }

    fn settings(&mut self) {
        let screen = self.screen("Settings", 3);
        for (collection, mode) in self.dark.clone() {
            let prop = Prop::Mode(collection, Some(mode));
            self.document.apply(Op::Set { node: screen, prop }).unwrap();
        }
        let body = self.body(screen, 16.0);
        self.add(body, self.text("Settings", "Title", "text/primary"));
        let profile = self.card(body, "Profile", 0.0, 16.0);
        let profile = self.add(profile, sized(row("Person", 14.0, [0.0; 4]), WIDE));
        self.add(profile, self.instance("Avatar", FIXED));
        let labels = self.add(profile, sized(column("Labels", 2.0, [0.0; 4]), WIDE));
        self.add(
            labels,
            self.text("Robin Beck", "Body strong", "text/primary"),
        );
        self.add(
            labels,
            self.text("robin@example.com", "Small", "text/muted"),
        );
        self.add(profile, self.icon("next"));

        self.add(body, self.text("Preferences", "Small strong", "text/muted"));
        let list = self.card(body, "Preferences", 0.0, 0.0);
        self.item(list, ["bell", "Notifications", "Push and email", "On"]);
        self.item(list, ["moon", "Appearance", "", "Dark"]);
        let row = self.add(list, sized(row("Unlock", 0.0, [0.0, 16.0, 0.0, 0.0]), WIDE));
        self.item(row, ["shield", "Unlock by face", "Or fingerprint", ""]);
        self.add(row, self.instance("Switch", FIXED));

        self.add(body, self.text("Account", "Small strong", "text/muted"));
        let list = self.card(body, "Account", 0.0, 0.0);
        self.item(list, ["bank", "Linked accounts", "", "3"]);
        self.item(list, ["card", "Cards and limits", "", ""]);
        self.item(list, ["help", "Help", "", ""]);
        self.tab_bar(screen, "Profile");
    }

    /// The layer with this name inside of another one, or on the first page.
    fn find(&self, parent: Option<NodeId>, name: &str) -> NodeId {
        let page = &self.document.pages()[0];
        let layers = match parent {
            Some(parent) => self.document.with_descendants(parent),
            None => page.children.clone(),
        };
        let is_it = |id: &NodeId| self.document.node(*id).unwrap().name == name;
        layers.into_iter().find(is_it).unwrap()
    }

    fn on_click(&mut self, layer: NodeId, action: Action) {
        let interaction = Interaction {
            trigger: Trigger::Click,
            actions: vec![action],
        };
        let prop = Prop::Interactions(vec![interaction]);
        self.document.apply(Op::Set { node: layer, prop }).unwrap();
    }

    /// The values that only change while playing. On Settings, "Linked accounts" counts up to
    /// five, and "Appearance" makes the other screens dark and light again.
    fn state(&mut self, settings: NodeId) {
        let mode = self.document.reserve_mode_id();
        let mut variable = |name: &str, value: VariableValue| Variable {
            id: self.document.reserve_variable_id(),
            name: name.to_owned(),
            kind: value.kind().unwrap(),
            values: [(mode, value)].into(),
        };
        let variables = vec![
            variable("accounts", VariableValue::Number(3.0)),
            variable("accounts_text", VariableValue::Text("3".to_owned())),
            variable("is_dark", VariableValue::Boolean(false)),
        ];
        let [accounts, text, is_dark] = [0, 1, 2].map(|index: usize| variables[index].id);
        let mut collections = self.document.collections().to_vec();
        let theme = collections[0].clone();
        collections.push(Collection {
            id: self.document.reserve_collection_id(),
            name: "State".to_owned(),
            modes: vec![Mode {
                id: mode,
                name: "Start".to_owned(),
            }],
            variables,
        });
        self.document
            .apply(Op::SetCollections(collections))
            .unwrap();

        let set = |variable, formula: &str, document: &Document| Action::SetVariable {
            variable: Some(variable),
            to: document.stored_formula(formula),
        };
        let branch = |condition: &str, actions, document: &Document| Branch {
            condition: document.stored_formula(condition),
            actions,
        };
        let row = self.find(Some(settings), "Linked accounts");
        let mut node = self.document.node(row).unwrap().clone();
        let value = self.part("Row", "Value");
        node.change(&[value], Prop::Binding(BindTarget::Content, Some(text)));
        let prop = Prop::Kind(node.kind);
        self.document.apply(Op::Set { node: row, prop }).unwrap();
        let document = &self.document;
        let count = vec![
            set(accounts, "accounts + 1", document),
            set(text, "'' + accounts", document),
        ];
        let count = Action::If {
            branches: vec![branch("accounts < 5", count, document)],
            otherwise: vec![],
        };
        let turn = |mode: usize, formula| {
            let mode = Some((theme.id, theme.modes[mode].id));
            vec![Action::SetMode { mode }, set(is_dark, formula, document)]
        };
        let appearance = Action::If {
            branches: vec![branch("is_dark", turn(0, "false"), document)],
            otherwise: turn(1, "true"),
        };
        self.on_click(row, count);
        let row = self.find(Some(settings), "Appearance");
        self.on_click(row, appearance);
    }

    /// What opens when somebody wants to do more.
    fn sheet(&mut self) -> NodeId {
        let sheet = column("More actions", 0.0, [12.0, 0.0, 28.0, 0.0]);
        let mut sheet = filled(sheet, self.colors["surface/card"]);
        sheet.corner_radii = [28.0, 28.0, 0.0, 0.0];
        sheet.parent = Parent::Page(self.document.pages()[0].id);
        sheet.size.width = SCREEN.width;
        sheet.sizing = [Sizing::Fixed, Sizing::Hug];
        let sheet = at(sheet, 500.0, SCREEN.height + 100.0);
        let sheet = self.document.add_node(sheet).unwrap();
        self.item(sheet, ["bank", "Add money", "From another bank", ""]);
        self.item(sheet, ["chart", "Set a budget", "For every month", ""]);
        self.item(sheet, ["help", "Get help", "We answer within an hour", ""]);
        sheet
    }

    /// Welcome leads to Home. From there, the tab bar leads everywhere.
    fn prototype(&mut self) {
        let sheet = self.sheet();
        let [welcome, home, spending, settings] =
            ["Welcome", "Home", "Spending", "Settings"].map(|name| self.find(None, name));
        let go = |target, kind| Action::Navigate {
            target: Some(target),
            transition: Transition {
                kind,
                ..Transition::default()
            },
        };
        self.state(settings);
        let start = self.find(Some(welcome), "Button");
        self.on_click(start, go(home, TransitionKind::Push));
        let all = self.find(Some(home), "See all");
        self.on_click(all, go(spending, TransitionKind::Slide));
        let back = self.find(Some(spending), "Round button");
        self.on_click(back, Action::Back);
        let more = self.find(Some(home), "More");
        let open = Action::OpenOverlay {
            target: Some(sheet),
            overlay: Overlay {
                place: OverlayPlace::Bottom,
                ..Overlay::default()
            },
            transition: Transition {
                kind: TransitionKind::Move,
                from: Side::Bottom,
                easing: Easing::Spring(0.0),
                duration: 400.0,
            },
        };
        self.on_click(more, open);
        for screen in [home, spending, settings] {
            let bar = self.find(Some(screen), "Tab bar");
            let mut node = self.document.node(bar).unwrap().clone();
            for (tab, target) in [
                ("Home", home),
                ("Insights", spending),
                ("Profile", settings),
            ] {
                if target == screen {
                    continue;
                }
                let interaction = Interaction {
                    trigger: Trigger::Click,
                    actions: vec![go(target, TransitionKind::Dissolve)],
                };
                let tab = self.part("Tab bar", tab);
                node.change(&[tab], Prop::Interactions(vec![interaction]));
            }
            let prop = Prop::Kind(node.kind);
            self.document.apply(Op::Set { node: bar, prop }).unwrap();
        }
        let page = self.document.pages()[0].id;
        let flow = Flow {
            name: "First visit".to_owned(),
            start: welcome,
        };
        for prop in [PageProp::Flows(vec![flow]), PageProp::Device(Device::Phone)] {
            self.document.apply(Op::SetPage { page, prop }).unwrap();
        }
    }
}
