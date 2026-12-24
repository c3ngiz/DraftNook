//! The bar with the tools at the bottom of the canvas.

use draftnook_doc::DocumentKind;
use draftnook_editor::{Command, Tool};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{ARROW_WIDTH, Icon, MenuItem, icon_menu, tool_button};
use eframe::egui::{Align, Layout, Rect, Sense, Ui, UiBuilder, Vec2, vec2};

use super::EditorApp;
use crate::canvas::board;
use crate::menus;

/// The shapes share one place in the toolbar, which shows the one that was used last.
pub(super) const SHAPES: [(Command, Tool, Icon); 6] = [
    (Command::RectangleTool, Tool::Rectangle, Icon::Square),
    (Command::EllipseTool, Tool::Ellipse, Icon::Circle),
    (Command::LineTool, Tool::Line, Icon::Minus),
    (Command::ArrowTool, Tool::Arrow, Icon::ArrowUpRight),
    (Command::PolygonTool, Tool::Polygon, Icon::Triangle),
    (Command::StarTool, Tool::Star, Icon::Star),
];

/// Between the buttons and the edge of the bar.
const PADDING: f32 = 6.0;

impl EditorApp {
    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        let shape = SHAPES
            .iter()
            .position(|(_, tool, _)| *tool == self.editor.tool);
        self.last_shape = shape.unwrap_or(self.last_shape);
        let left = [
            match self.editor.tool {
                Tool::Scale => (Command::ScaleTool, Tool::Scale, Icon::Scaling),
                _ => (Command::MoveTool, Tool::Move, Icon::MousePointer2),
            },
            (Command::FrameTool, Tool::Frame, Icon::Frame),
            SHAPES[self.last_shape],
        ];
        // Between both parts is the arrow that opens the menu with the shapes.
        let right = [
            (Command::PenTool, Tool::Pen, Icon::PenTool),
            match self.editor.tool {
                Tool::Bucket => (Command::BucketTool, Tool::Bucket, Icon::PaintBucket),
                _ => (Command::PencilTool, Tool::Pencil, Icon::Pencil),
            },
            (Command::TextTool, Tool::Text, Icon::Type),
        ];
        // Only there while it is of use, because the toolbar has little room.
        let can_combine = self.editor.is_enabled(Command::Union);
        let is_dev_mode = self.editor.is_dev_mode();
        let has_dev_mode = self.is(DocumentKind::Design);
        let extra = usize::from(can_combine) + usize::from(has_dev_mode);
        let buttons = left.len() + right.len() + extra;
        let (buttons, arrow) = match is_dev_mode {
            true => (1, 0.0),
            false => (buttons, ARROW_WIDTH),
        };
        let width = buttons as f32 * (height::TOOLBAR_CONTROL + space::XS) - space::XS + arrow;
        self.toolbar_area(ui, width).scope(|ui| {
            if is_dev_mode {
                return self.dev_mode_button(ui);
            }
            for tool in left {
                self.tool(ui, tool);
            }
            ui.spacing_mut().item_spacing.x = 0.0;
            let shapes = SHAPES.map(|(command, ..)| menus::item(&self.editor, command));
            self.tool_menu(ui, "Shapes", &shapes);
            ui.spacing_mut().item_spacing.x = space::XS;
            for tool in right {
                self.tool(ui, tool);
            }
            if can_combine {
                let items = menus::SHAPES.map(|command| menus::item(&self.editor, command));
                let control = vec2(height::TOOLBAR_CONTROL, height::TOOLBAR_CONTROL);
                let (icon, size) = (Icon::SquaresUnite, control);
                let command = icon_menu(ui, &self.theme, icon, "Combine shapes", size, &items);
                if let Some(command) = command {
                    self.run(ui.ctx(), command);
                }
            }
            if has_dev_mode {
                self.dev_mode_button(ui);
            }
        });
    }

    pub(super) fn board_toolbar(&mut self, ui: &mut Ui) {
        let menus = board::TOOLS.iter().filter(|group| group.len() > 1).count();
        let width = board::TOOLS.len() as f32 * (height::TOOLBAR_CONTROL + space::XS)
            + menus as f32 * ARROW_WIDTH
            - space::XS;
        self.toolbar_area(ui, width).scope(|ui| {
            for (index, group) in board::TOOLS.iter().enumerate() {
                let used = group
                    .iter()
                    .position(|(_, tool, _)| *tool == self.editor.tool);
                let last = &mut self.last_tools[index];
                *last = used.unwrap_or(*last);
                let tool = group[*last];
                if group.len() == 1 {
                    self.tool(ui, tool);
                    continue;
                }
                ui.push_id(index, |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.tool(ui, tool);
                    let items = group.iter();
                    let items = items.map(|(command, ..)| menus::item(&self.editor, *command));
                    let name = format!("More tools like {}", tool.0.info().name);
                    self.tool_menu(ui, &name, &items.collect::<Vec<_>>());
                });
            }
        });
    }

    /// The arrow beside a tool, which opens others of its kind.
    fn tool_menu(&mut self, ui: &mut Ui, name: &str, items: &[MenuItem<Command>]) {
        let size = vec2(ARROW_WIDTH, height::TOOLBAR_CONTROL);
        let command = icon_menu(ui, &self.theme, Icon::ChevronDown, name, size, items);
        if let Some(command) = command {
            self.run(ui.ctx(), command);
        }
    }

    /// An empty bar at the bottom of the canvas, for buttons beside each other. They need
    /// this width, without the padding.
    fn toolbar_area(&self, ui: &mut Ui, width: f32) -> Ui {
        let size = vec2(width, height::TOOLBAR_CONTROL) + Vec2::splat(2.0 * PADDING);
        let center = ui.max_rect().center_bottom() - vec2(0.0, space::L + size.y / 2.0);
        let rect = Rect::from_center_size(center, size);
        self.floating(ui, rect);
        let inside = UiBuilder::new()
            .max_rect(rect.shrink(PADDING))
            .layout(Layout::left_to_right(Align::Center));
        let mut ui = ui.new_child(inside);
        // The free space between two buttons must not start a gesture on the canvas.
        ui.interact(rect, ui.scope_id().with("toolbar"), Sense::DRAG);
        ui.spacing_mut().item_spacing.x = space::XS;
        ui
    }

    fn dev_mode_button(&mut self, ui: &mut Ui) {
        let info = Command::DevMode.info();
        let (icon, shortcut) = (Icon::CodeXml, Some(info.shortcut()));
        let is_on = self.editor.is_dev_mode();
        if tool_button(ui, &self.theme, icon, info.name, shortcut, is_on).clicked() {
            self.run(ui.ctx(), Command::DevMode);
        }
    }

    pub(super) fn tool(&mut self, ui: &mut Ui, (command, tool, icon): (Command, Tool, Icon)) {
        let info = command.info();
        let shortcut = Some(info.shortcut()).filter(|text| !text.is_empty());
        let selected = self.editor.tool == tool;
        if tool_button(ui, &self.theme, icon, info.name, shortcut, selected).clicked() {
            self.run(ui.ctx(), command);
        }
    }
}
