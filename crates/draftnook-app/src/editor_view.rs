//! The design editor (S-2): rail, left panel, inspector, and the canvas with its toolbar.

use draftnook_doc::Document;
use draftnook_doc::kurbo::{Point, Vec2};
use draftnook_editor::View;
use draftnook_scene::Scene;
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{Icon, Theme, fonts, icon_button};
use eframe::egui::{
    CentralPanel, CursorIcon, Frame, Key, Margin, Panel, PointerButton, Pos2, Rect, Role, Sense,
    Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};

use crate::canvas::Canvas;

const RAIL_WIDTH: f32 = 56.0;
const PANEL_WIDTH: f32 = 240.0;
/// At the smallest window size the canvas keeps a usable width between both panels.
const PANEL_WIDTHS: std::ops::RangeInclusive<f32> = 200.0..=320.0;

pub struct EditorApp {
    theme: Theme,
    canvas: Canvas,
    view: View,
    show_left_panel: bool,
}

impl EditorApp {
    /// Opens the first page of the document.
    pub fn new(theme: Theme, document: &Document) -> Self {
        let scene = match document.pages().first() {
            Some(page) => draftnook_scene::build(document, page.id),
            None => Scene::default(),
        };
        Self {
            theme,
            canvas: Canvas::new(scene),
            view: View::default(),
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
        self.navigate(ui);
        self.canvas.show(ui, self.view.to_affine());

        let area = ui.max_rect();
        if self.canvas.is_empty() {
            self.pill(ui, area.center(), "Press F to draw a frame");
        }

        // The toolbar is empty until the first tool exists.
        let size = vec2(PANEL_WIDTH, height::TOOLBAR_CONTROL + 2.0 * space::XS);
        let position = area.center_bottom() - vec2(0.0, space::L + size.y / 2.0);
        self.floating(ui, Rect::from_center_size(position, size));
    }

    /// Pans with the scroll wheel, the middle mouse button, or Space and dragging.
    /// Zooms with Ctrl and the scroll wheel, or by pinching on a touchpad.
    fn navigate(&mut self, ui: &Ui) {
        // DRAG alone, so that Tab does not stop at the canvas.
        let response = ui.interact(ui.max_rect(), ui.scope_id().with("canvas"), Sense::DRAG);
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
        self.view = self
            .view
            .pan_by(Vec2::new(distance.x.into(), distance.y.into()));

        if let Some(pointer) = response.hover_pos() {
            let pointer = pointer - ui.max_rect().min;
            let pointer = Point::new(pointer.x.into(), pointer.y.into());
            let factor = ui.input(|input| input.zoom_delta());
            self.view = self.view.zoom_at(pointer, factor.into());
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
            .show(ui, |ui| ui.take_available_space());
        CentralPanel::no_frame()
            .frame(Frame::new().fill(self.theme.canvas_background))
            .show(ui, |ui| self.canvas(ui));
    }
}
