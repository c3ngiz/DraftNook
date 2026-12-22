//! The design editor (S-2): rail, left panel, inspector, and the canvas with its toolbar.

use draftnook_doc::Document;
use draftnook_doc::kurbo::{Point, Size, Vec2};
use draftnook_editor::{COMMANDS, Command, Editor};
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{Icon, MenuItem, Theme, fonts, icon_button, menu_button};
use eframe::egui::{
    Align, CentralPanel, Context, CursorIcon, Frame, Key, Layout, Margin, Panel, PointerButton,
    Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};

use crate::canvas::Canvas;
use crate::{overlay, shortcuts};

const RAIL_WIDTH: f32 = 56.0;
const PANEL_WIDTH: f32 = 240.0;
/// At the smallest window size the canvas keeps a usable width between both panels.
const PANEL_WIDTHS: std::ops::RangeInclusive<f32> = 200.0..=320.0;

pub struct EditorApp {
    theme: Theme,
    canvas: Canvas,
    editor: Editor,
    show_left_panel: bool,
}

impl EditorApp {
    pub fn new(ctx: &Context, theme: Theme, document: Document) -> Self {
        Self {
            theme,
            canvas: Canvas::new(ctx),
            editor: Editor::new(document),
            show_left_panel: true,
        }
    }

    fn rail(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            let open = self.show_left_panel;
            if icon_button(ui, &self.theme, Icon::File, "File", None, open).clicked() {
                self.show_left_panel = !open;
            }
        });
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let size = Size::new(area.width().into(), area.height().into());
        self.editor.set_canvas_size(size);
        for command in shortcuts::pressed(ui) {
            self.editor.run(command);
        }
        self.read_pointer(ui);
        self.canvas
            .show(ui, self.editor.scene(), self.editor.view.to_affine());
        overlay::show(ui, &self.theme, &self.editor);

        if self.editor.scene().items.is_empty() {
            self.pill(ui, area.center(), "Press F to draw a frame");
        }

        // The toolbar is empty until the first tool exists.
        let size = vec2(PANEL_WIDTH, height::TOOLBAR_CONTROL + 2.0 * space::XS);
        let position = area.center_bottom() - vec2(0.0, space::L + size.y / 2.0);
        self.floating(ui, Rect::from_center_size(position, size));
    }

    fn inspector(&mut self, ui: &mut Ui) {
        let zoom = [
            Command::ZoomActual,
            Command::ZoomFit,
            Command::ZoomSelection,
        ];
        let items: Vec<_> = COMMANDS
            .iter()
            .filter(|info| zoom.contains(&info.command))
            .map(|info| MenuItem {
                action: info.command,
                label: info.name,
                shortcut: info.shortcuts[0],
            })
            .collect();
        let label = format!("{:.0}%", self.editor.view.zoom() * 100.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if let Some(command) = menu_button(ui, &self.theme, "Zoom", &label, &items) {
                self.editor.run(command);
            }
        });
    }

    fn read_pointer(&mut self, ui: &Ui) {
        // DRAG alone, so that Tab does not stop at the canvas.
        let response = ui.interact(ui.max_rect(), ui.scope_id().with("canvas"), Sense::DRAG);
        self.navigate(ui, &response);
        let space_down = ui.input(|input| input.key_down(Key::Space));
        if response.drag_started_by(PointerButton::Primary)
            && !space_down
            && let Some(pointer) = response.interact_pointer_pos()
        {
            self.editor.pointer_down(canvas_point(ui, pointer));
        }
    }

    /// Pans with the scroll wheel, the middle mouse button, or Space and dragging.
    /// Zooms with Ctrl and the scroll wheel, or by pinching on a touchpad.
    fn navigate(&mut self, ui: &Ui, response: &Response) {
        let space_down = ui.input(|input| input.key_down(Key::Space));
        let mut distance = eframe::egui::Vec2::ZERO;
        if response.dragged_by(PointerButton::Middle)
            || (space_down && response.dragged_by(PointerButton::Primary))
        {
            distance += response.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if space_down && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if response.hovered() {
            distance += ui.input(|input| input.smooth_scroll_delta());
        }
        let view = &mut self.editor.view;
        *view = view.pan_by(Vec2::new(distance.x.into(), distance.y.into()));

        if let Some(pointer) = response.hover_pos() {
            let factor = ui.input(|input| input.zoom_delta());
            *view = view.zoom_at(canvas_point(ui, pointer), factor.into());
        }
    }

    /// Text on its own background, so it is readable on every canvas color.
    fn pill(&self, ui: &Ui, center: Pos2, text: &str) {
        let font = fonts::regular(fonts::size::BODY);
        let text = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font, self.theme.text_primary);
        let rect = Rect::from_center_size(center, text.size() + 2.0 * vec2(space::M, space::S));
        self.floating(ui, rect);
        // Painted text is invisible to screen readers, so tell them what it says.
        ui.interact(rect, ui.scope_id().with("hint"), Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Label, true, text.text()));
        ui.painter()
            .galley(center - text.size() / 2.0, text, self.theme.text_primary);
    }

    fn floating(&self, ui: &Ui, rect: Rect) {
        ui.painter().rect(
            rect,
            radius::TOOLBAR,
            self.theme.surface_panel,
            Stroke::new(1.0, self.theme.border_subtle),
            StrokeKind::Inside,
        );
    }
}

/// The editor counts from the top left corner of the canvas.
fn canvas_point(ui: &Ui, pointer: Pos2) -> Point {
    let point = pointer - ui.max_rect().min;
    Point::new(point.x.into(), point.y.into())
}

impl eframe::App for EditorApp {
    // The order matters: each panel takes its part of the space that is left, and the
    // canvas gets the rest.
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let panel = Frame::new()
            .fill(self.theme.surface_panel)
            .inner_margin(Margin::same(space::S as i8));

        Panel::left("rail")
            .exact_size(RAIL_WIDTH)
            .resizable(false)
            .frame(panel)
            .show(ui, |ui| self.rail(ui));
        if self.show_left_panel {
            Panel::left("left_panel")
                .default_size(PANEL_WIDTH)
                .size_range(PANEL_WIDTHS)
                .frame(panel)
                .show(ui, |ui| ui.take_available_space());
        }
        Panel::right("inspector")
            .default_size(PANEL_WIDTH)
            .size_range(PANEL_WIDTHS)
            .frame(panel)
            .show(ui, |ui| {
                self.inspector(ui);
                ui.take_available_space();
            });
        CentralPanel::no_frame()
            .frame(Frame::new().fill(self.theme.canvas_background))
            .show(ui, |ui| self.canvas(ui));
    }
}
