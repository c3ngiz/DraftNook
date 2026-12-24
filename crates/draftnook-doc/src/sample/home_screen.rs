//! The home screens of a small banking app, built with auto layout only.

use kurbo::{Point, Rect, Size};

use crate::{
    Align, AutoLayout, Color, Direction, Document, Fill, Gap, Node, NodeId, NodeKind, Op, Parent,
    Prop, Sizing, TextContent,
};

const GAP: f64 = 40.0;

/// Several copies next to each other. No layer has a position, except for the screens
/// themselves. `measure` returns the size of a text, because this crate has no fonts.
pub fn home_screens(count: usize, measure: impl Fn(&TextContent) -> Size) -> Document {
    let mut document = Document::new();
    let page = document.add_page("Page 1");
    for index in 0..count {
        let origin = Point::new(index as f64 * (SCREEN.width + GAP), 0.0);
        let rect = Rect::from_origin_size(origin, SCREEN);
        let mut screen = Node::frame(Parent::Page(page), "Home", rect);
        screen.layout = Some(AutoLayout {
            padding: [32.0, 20.0, 12.0, 20.0],
            ..layout(Direction::Column, 24.0)
        });
        if let Some(screen) = document.add_node(screen) {
            home_screen(&mut document, screen, &measure);
        }
    }
    document
}

const SCREEN: Size = Size::new(390.0, 760.0);
const HUG: [Sizing; 2] = [Sizing::Hug; 2];
const FULL_WIDTH: [Sizing; 2] = [Sizing::Fill, Sizing::Hug];
const INK: Color = Color::hex(0x1B1A18);
const MUTED: Color = Color::hex(0x6B6760);
const PAPER: Color = Color::hex(0xF3F1EC);
const TEAL: Color = Color::hex(0x0F766E);
const WHITE: Color = Color::hex(0xFFFFFF);

fn home_screen(document: &mut Document, screen: NodeId, measure: &dyn Fn(&TextContent) -> Size) {
    let text = |document: &mut Document, parent, text: &str, size, weight, color| {
        let content = TextContent {
            size,
            weight,
            ..TextContent::new(text)
        };
        let rect = measure(&content).to_rect();
        let kind = NodeKind::Text(content);
        document.add_node(Node::shape(Parent::Node(parent), text, rect, color, kind));
    };
    let spread = AutoLayout {
        gap: Gap::Auto,
        ..centered(Direction::Row, 0.0)
    };
    let header = frame(document, screen, "Header", spread.clone(), FULL_WIDTH);
    let greeting = frame(
        document,
        header,
        "Greeting",
        layout(Direction::Column, 4.0),
        HUG,
    );
    text(document, greeting, "Good morning", 14.0, 400, MUTED);
    text(document, greeting, "Marlow", 24.0, 700, INK);
    circle(document, header, "Avatar", 44.0, TEAL);

    let balance = AutoLayout {
        padding: [20.0; 4],
        ..layout(Direction::Column, 8.0)
    };
    let card = frame(document, screen, "Balance", balance, FULL_WIDTH);
    paint(document, card, TEAL);
    text(document, card, "Balance", 14.0, 400, WHITE);
    text(document, card, "€ 2,480.50", 32.0, 700, WHITE);

    let actions = frame(
        document,
        screen,
        "Actions",
        layout(Direction::Row, 12.0),
        FULL_WIDTH,
    );
    for name in ["Send", "Request", "Cards"] {
        let action = AutoLayout {
            padding: [14.0, 8.0, 14.0, 8.0],
            ..centered(Direction::Column, 8.0)
        };
        let action = frame(document, actions, name, action, FULL_WIDTH);
        paint(document, action, PAPER);
        circle(document, action, "Icon", 28.0, TEAL);
        text(document, action, name, 13.0, 500, INK);
    }

    // Takes the rest of the height, so the bar below stays at the bottom.
    let list = frame(
        document,
        screen,
        "Recent",
        layout(Direction::Column, 16.0),
        [Sizing::Fill; 2],
    );
    text(document, list, "Recent", 18.0, 600, INK);
    for (name, date, amount) in [
        ("Bakery", "Today", "− € 6.40"),
        ("Salary", "Yesterday", "+ € 2,150.00"),
        ("Train ticket", "Monday", "− € 38.00"),
    ] {
        let row = frame(
            document,
            list,
            name,
            centered(Direction::Row, 12.0),
            FULL_WIDTH,
        );
        circle(document, row, "Icon", 40.0, PAPER);
        let labels = frame(
            document,
            row,
            "Labels",
            layout(Direction::Column, 2.0),
            FULL_WIDTH,
        );
        text(document, labels, name, 15.0, 500, INK);
        text(document, labels, date, 13.0, 400, MUTED);
        text(document, row, amount, 15.0, 600, INK);
    }

    let bar = AutoLayout {
        padding: [12.0, 24.0, 12.0, 24.0],
        ..spread
    };
    let bar = frame(document, screen, "Tab bar", bar, FULL_WIDTH);
    paint(document, bar, PAPER);
    for (name, color) in [("Home", TEAL), ("Cards", MUTED), ("Profile", MUTED)] {
        text(document, bar, name, 13.0, 600, color);
    }
}

fn layout(direction: Direction, gap: f64) -> AutoLayout {
    AutoLayout {
        gap: Gap::Fixed(gap),
        ..AutoLayout::new(direction)
    }
}

fn centered(direction: Direction, gap: f64) -> AutoLayout {
    let mut layout = layout(direction, gap);
    match direction {
        Direction::Row => layout.align.vertical = Align::Center,
        Direction::Column => layout.align.horizontal = Align::Center,
    }
    layout
}

fn frame(
    document: &mut Document,
    parent: NodeId,
    name: &str,
    layout: AutoLayout,
    sizing: [Sizing; 2],
) -> NodeId {
    let mut node = Node::frame(Parent::Node(parent), name, Size::new(10.0, 10.0).to_rect());
    node.fills = vec![];
    node.layout = Some(layout);
    node.sizing = sizing;
    // The parent exists, so there is always an ID.
    document.add_node(node).unwrap_or(parent)
}

fn paint(document: &mut Document, node: NodeId, color: Color) {
    for prop in [
        Prop::Fills(vec![Fill::solid(color)]),
        Prop::CornerRadii([16.0; 4]),
    ] {
        // Both values are valid.
        _ = document.apply(Op::Set { node, prop });
    }
}

fn circle(document: &mut Document, parent: NodeId, name: &str, size: f64, color: Color) {
    let rect = Size::new(size, size).to_rect();
    let kind = NodeKind::FULL_ELLIPSE;
    document.add_node(Node::shape(Parent::Node(parent), name, rect, color, kind));
}
