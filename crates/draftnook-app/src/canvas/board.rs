//! What a whiteboard shows in other ways than a design: its background and its tools.

use draftnook_editor::{Command, Stamp, Tool, View};
use draftnook_ui::fonts::ICON_FONT;
use draftnook_ui::{Icon, Theme};
use eframe::egui::{Mesh, Rect, Shape, Ui, pos2, vec2};

/// The distance between two dots, in units of the page.
const DOT_DISTANCE: f64 = 24.0;
/// Closer dots would look like a gray area. In points.
const MIN_DISTANCE: f64 = 16.0;
const DOT_SIZE: f32 = 1.5;

type Tools = &'static [(Command, Tool, Icon)];

/// The buttons of the toolbar. Tools of one group share a button, which shows the one that
/// was used last, and a menu.
pub const TOOLS: [Tools; 9] = [
    &[(Command::MoveTool, Tool::Move, Icon::MousePointer2)],
    &[(Command::StickyTool, Tool::Sticky, Icon::StickyNote)],
    &[
        (Command::RectangleTool, Tool::Rectangle, Icon::Square),
        (Command::RoundedTool, Tool::Rounded, Icon::Squircle),
        (Command::EllipseTool, Tool::Ellipse, Icon::Circle),
        (Command::DiamondTool, Tool::Diamond, Icon::Diamond),
        (Command::PolygonTool, Tool::Polygon, Icon::Triangle),
    ],
    &[(Command::ConnectorTool, Tool::Connector, Icon::Spline)],
    &[
        (Command::MarkerTool, Tool::Marker, Icon::PenLine),
        (
            Command::HighlighterTool,
            Tool::Highlighter,
            Icon::Highlighter,
        ),
        (Command::EraserTool, Tool::Eraser, Icon::Eraser),
    ],
    &[(Command::StampTool, Tool::Stamp, Icon::Stamp)],
    &[(Command::TextTool, Tool::Text, Icon::Type)],
    &[
        (Command::TableTool, Tool::Table, Icon::Table),
        (Command::CodeTool, Tool::Code, Icon::CodeXml),
    ],
    &[(Command::SectionTool, Tool::Section, Icon::SquareDashed)],
];

/// The signs that can be put on a board.
pub const STAMPS: [(&str, Icon); 20] = [
    ("Thumbs up", Icon::ThumbsUp),
    ("Thumbs down", Icon::ThumbsDown),
    ("Heart", Icon::Heart),
    ("Star", Icon::Star),
    ("Smile", Icon::Smile),
    ("Check", Icon::CircleCheck),
    ("Cross", Icon::CircleX),
    ("Question", Icon::CircleQuestionMark),
    ("Warning", Icon::TriangleAlert),
    ("Idea", Icon::Lightbulb),
    ("Flag", Icon::Flag),
    ("Person", Icon::CircleUser),
    ("Clock", Icon::Clock),
    ("Lock", Icon::Lock),
    ("Search", Icon::Search),
    ("Fire", Icon::Flame),
    ("Rocket", Icon::Rocket),
    ("Target", Icon::Target),
    ("Bug", Icon::Bug),
    ("Money", Icon::CircleDollarSign),
];

pub fn stamp((name, icon): (&str, Icon)) -> Option<Stamp> {
    Some(Stamp {
        name: name.to_owned(),
        shape: draftnook_text::icon(ICON_FONT, icon.into())?,
    })
}

/// A grid of dots behind everything. It only helps the eye and is never exported.
pub fn dots(ui: &Ui, theme: &Theme, view: View) {
    let area = ui.max_rect();
    let distance = distance(view.zoom()) as f32;
    let start = view.to_screen((0.0, 0.0).into());
    // One mesh for all of them, because there can be thousands.
    let mut mesh = Mesh::default();
    let mut y = (start.y as f32).rem_euclid(distance);
    while y < area.height() {
        let mut x = (start.x as f32).rem_euclid(distance);
        while x < area.width() {
            let center = area.min + pos2(x, y).to_vec2();
            let dot = Rect::from_center_size(center, vec2(DOT_SIZE, DOT_SIZE));
            mesh.add_colored_rect(dot, theme.canvas_text.gamma_multiply(0.4));
            x += distance;
        }
        y += distance;
    }
    ui.painter_at(area).add(Shape::mesh(mesh));
}

/// On the screen. Every second dot disappears when they get too close to each other.
fn distance(zoom: f64) -> f64 {
    let mut distance = DOT_DISTANCE * zoom;
    while distance < MIN_DISTANCE {
        distance *= 2.0;
    }
    distance
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_never_get_too_close() {
        assert_eq!(distance(1.0), 24.0);
        assert_eq!(distance(0.5), 24.0);
        assert!(distance(0.02) >= MIN_DISTANCE);
    }
}
