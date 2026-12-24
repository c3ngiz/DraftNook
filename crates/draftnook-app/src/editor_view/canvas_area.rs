//! The canvas with everything on it, and what the mouse and the keyboard do there.

use std::sync::Arc;

use draftnook_doc::kurbo::{Point, Size, Vec2};
use draftnook_doc::{DocumentKind, NodeId};
use draftnook_editor::{Command, PastePlace, Tool};
use draftnook_scene::Scene;
use draftnook_ui::tokens::{self, height, space};
use draftnook_ui::{Theme, context_menu, fonts, rename_field};
use eframe::egui::{
    CursorIcon, Event, Key, PointerButton, Pos2, Rect, Response, Role, Sense, Ui, WidgetInfo, vec2,
};

use super::EditorApp;
use super::side_panels::LeftPanel;
use crate::canvas::frame_names::{self, FrameName};
use crate::canvas::{agent_marks, board, eyedropper, grid_handles, overlay, rulers, typing};
use crate::panels::handoff;
use crate::{menus, shortcuts};

/// The layer whose name is being typed.
pub(super) struct Renaming {
    node: NodeId,
    name: String,
}

fn resize_cursor(direction: Vec2) -> CursorIcon {
    // Opposite directions share a cursor. Each of the four covers 45 degrees.
    let angle = direction.atan2().to_degrees().rem_euclid(180.0);
    match (angle / 45.0).round() as u8 {
        1 => CursorIcon::ResizeNwSe,
        2 => CursorIcon::ResizeVertical,
        3 => CursorIcon::ResizeNeSw,
        _ => CursorIcon::ResizeHorizontal,
    }
}

impl EditorApp {
    /// The scene for the canvas.
    fn shown_scene(&mut self, marks: &Theme) -> Arc<Scene> {
        let scene = self.editor.scene();
        let zoom = self.editor.view.zoom();
        let is_current = |(from, at, _): &&(Arc<Scene>, f64, Arc<Scene>)| {
            Arc::ptr_eq(from, scene) && *at == zoom && self.editor.shows_outlines()
        };
        if let Some((_, _, outlines)) = self.outlines.as_ref().filter(is_current) {
            return Arc::clone(outlines);
        }
        let color = overlay::color(marks.canvas_text);
        let outlines = self.editor.outlines(color).map(Arc::new);
        let shown = Arc::clone(outlines.as_ref().unwrap_or(scene));
        self.outlines = outlines.map(|outlines| (Arc::clone(scene), zoom, outlines));
        shown
    }

    pub(super) fn canvas(&mut self, ui: &mut Ui, keys_are_taken: bool, escape_is_taken: bool) {
        let marks = tokens::for_canvas(self.canvas_color());
        let area = ui.max_rect();
        let size = Size::new(area.width().into(), area.height().into());
        self.editor.set_canvas_size(size);
        self.finish_loading_fonts();
        typing::read(ui, &mut self.editor);
        if !keys_are_taken {
            self.read_keys(ui);
        }
        self.place_files(ui);
        if let Some((component, at)) = self.dropped.take()
            && ui.max_rect().contains(at)
        {
            let at = overlay::canvas_point(ui, at);
            self.editor.place_component(component, Some(at));
        }
        let ready = match self.editor.is_dev_mode() {
            true => self.editor.ready_frames().to_vec(),
            false => vec![],
        };
        let names = frame_names::layout(ui, marks, &self.editor, &ready);
        let response = self.read_pointer(ui, &names, escape_is_taken);
        let pointer = response
            .hover_pos()
            .map(|pointer| overlay::canvas_point(ui, pointer));
        self.canvas_menu(ui, &response, pointer);
        let scene = self.shown_scene(marks);
        if self.is(DocumentKind::Board) && !self.editor.shows_outlines() {
            board::dots(ui, marks, self.editor.view);
        }
        self.canvas.show(ui, &scene, self.editor.view.to_affine());
        frame_names::show(ui, &names);
        overlay::show(ui, marks, &self.editor, pointer);
        let is_open = self.left_panel == Some(LeftPanel::Agents) && !self.hides_interface;
        let changed = self.agents.changed(ui.ctx(), &self.editor, is_open);
        agent_marks::show(ui, marks, &self.editor, changed);
        if self.editor.is_dev_mode()
            && let Some(layer) = handoff::signs(ui, &self.theme, &self.editor)
        {
            self.editor.select(layer);
        }
        let is_on_name = |at| frame_names::at(&names, at).is_some();
        let is_busy = self.editor.is_dragging();
        if let Some(at) = response.interact_pointer_pos().or(response.hover_pos())
            && self.editor.rotates_at(overlay::canvas_point(ui, at))
            && (is_busy || !is_on_name(at))
            && !ui.input(|input| input.key_down(Key::Space))
        {
            let angle = self.editor.shown_angle();
            overlay::turning_pointer(ui, marks, at, angle);
        }
        self.canvas_edit = grid_handles::show(ui, marks, &self.editor);
        rulers::show(ui, &self.theme, &self.editor);
        typing::show(ui, marks, &self.editor);
        self.rename_on_canvas(ui, &names);

        let is_empty = self.editor.scene().items.is_empty();
        if is_empty && self.editor.tool == Tool::Move && !self.editor.is_dev_mode() {
            let hint = match self.is(DocumentKind::Board) {
                true => "Press S and click to add a sticky note",
                false => "Press F to draw a frame",
            };
            self.pill(ui, area.center(), hint);
        }

        if !self.hides_interface {
            match self.is(DocumentKind::Board) {
                true => self.board_toolbar(ui),
                false => self.toolbar(ui),
            }
        }
        eyedropper::show(ui, &self.theme, &self.editor);
    }

    pub(super) fn read_keys(&mut self, ui: &Ui) {
        for event in shortcuts::clipboard_events(ui) {
            match event {
                Event::Copy => self.run(ui.ctx(), Command::Copy),
                Event::Cut => self.run(ui.ctx(), Command::Cut),
                Event::PasteImage(image) => self.importer.read_pixels(ui.ctx(), &image),
                Event::Paste(text) => {
                    // No text arrives if the clipboard is empty or has an image. Then the
                    // place must not count for a later one.
                    let (place, asked) = std::mem::take(&mut self.paste_place);
                    let is_answer = ui.ctx().cumulative_frame_nr() <= asked + 1;
                    let place = if is_answer { place } else { PastePlace::Center };
                    self.editor.paste(&text, place);
                }
                _ => {}
            }
        }
        for command in shortcuts::pressed(ui) {
            self.run(ui.ctx(), command);
        }
        let distance = shortcuts::nudge(ui, [self.settings.step, self.settings.large_step]);
        if distance != Vec2::ZERO {
            self.editor.nudge(distance);
        }
    }

    /// Starts reading dropped files, and places the ones that are finished.
    fn place_files(&mut self, ui: &Ui) {
        let (dropped, pointer) = ui.input(|input| {
            let files = input.raw.dropped_files.iter();
            let paths: Vec<_> = files.map(|file| file.path().to_owned()).collect();
            (paths, input.pointer.latest_pos())
        });
        if !dropped.is_empty() {
            self.importer.read_files(ui.ctx(), dropped, pointer);
        }
        while let Some(imported) = self.importer.next() {
            let position = imported.position.filter(|at| ui.max_rect().contains(*at));
            let position = position.map(|at| overlay::canvas_point(ui, at));
            if !imported.documents.is_empty() {
                self.editor.place(imported.documents, position);
            }
            if !imported.errors.is_empty() {
                self.tell(imported.errors.join("\n"));
            }
        }
    }

    fn rename_on_canvas(&mut self, ui: &mut Ui, names: &[FrameName]) {
        let Some(Renaming { node, name }) = &mut self.renaming else {
            return;
        };
        let done = match names.iter().find(|name| name.node == *node) {
            Some(label) => {
                let size = vec2(label.rect.width().max(120.0), height::CONTROL);
                let rect = Rect::from_min_size(label.rect.left_bottom() - vec2(0.0, size.y), size);
                rename_field(ui, &self.theme, "Frame name", name, rect)
            }
            // For example after switching to another page.
            None => true,
        };
        if done && let Some(Renaming { node, name }) = self.renaming.take() {
            self.editor.rename(node, &name);
        }
    }

    fn canvas_menu(&mut self, ui: &Ui, response: &Response, pointer: Option<Point>) {
        let is_clicked = ui.input(|input| input.pointer.secondary_clicked());
        let is_clicked = is_clicked && !self.editor.is_dragging();
        let pointer = pointer.filter(|_| is_clicked);
        if let Some(pointer) = pointer {
            self.editor.select_at(pointer);
        }
        let commands = match self.editor.selection().is_empty() {
            true => menus::CANVAS,
            false => menus::LAYERS,
        };
        let sections = || menus::sections(&self.editor, commands);
        if let Some(command) = context_menu(ui, &self.theme, response, pointer.is_some(), sections)
        {
            self.run(ui.ctx(), command);
        }
    }

    fn read_pointer(&mut self, ui: &Ui, names: &[FrameName], escape_is_taken: bool) -> Response {
        // DRAG alone, so that Tab does not stop at the canvas.
        let response = ui.interact(ui.max_rect(), ui.scope_id().with("canvas"), Sense::DRAG);
        self.navigate(ui, &response);
        let modifiers = overlay::modifiers(ui);
        let (space_down, escape) =
            ui.input(|input| (input.key_down(Key::Space), input.key_pressed(Key::Escape)));
        let is_blocked = shortcuts::are_blocked(ui) && !typing::has_focus(ui);
        if escape && !escape_is_taken && !is_blocked {
            self.editor.cancel();
        }
        if let Some(pointer) = response.hover_pos()
            && self.editor.is_in_text(overlay::canvas_point(ui, pointer))
        {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        if let Some(pointer) = response.hover_pos()
            && let Some(direction) = self
                .editor
                .resize_direction(overlay::canvas_point(ui, pointer))
        {
            ui.ctx().set_cursor_icon(resize_cursor(direction));
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            // The window can lose the pointer without a release, for example to a dialog.
            if self.editor.is_dragging() {
                self.editor.cancel();
            }
            if response.hovered() && !self.editor.tool.selects() && !space_down {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            return response;
        };
        let name = frame_names::at(names, pointer).filter(|_| {
            self.editor.tool.selects()
                && !self.editor.is_on_ruler(overlay::canvas_point(ui, pointer))
        });
        let double_click =
            ui.input(|input| input.pointer.button_double_clicked(PointerButton::Primary));
        if double_click
            && self.editor.is_enabled(Command::Rename)
            && let Some(name) = name
            && let Some(node) = self.editor.document().node(name.node)
        {
            self.renaming = Some(Renaming {
                node: name.node,
                name: node.name.clone(),
            });
        }
        let pointer = overlay::canvas_point(ui, pointer);
        if response.drag_started_by(PointerButton::Primary) && !space_down {
            match name {
                Some(name) => self.editor.pick_up(name.node, pointer, modifiers),
                None => self.editor.pointer_down(pointer, modifiers),
            }
            if self.editor.is_typing() {
                typing::take_focus(ui);
            }
        }
        self.editor.pointer_move(pointer, modifiers);
        if response.drag_stopped_by(PointerButton::Primary) {
            self.editor.pointer_up();
        }
        if double_click && name.is_none() && !space_down {
            self.editor.double_click(pointer);
        }
        if ui.input(|input| input.pointer.button_triple_clicked(PointerButton::Primary)) {
            self.editor.triple_click();
        }
        response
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
            *view = view.zoom_at(overlay::canvas_point(ui, pointer), factor.into());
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
}
