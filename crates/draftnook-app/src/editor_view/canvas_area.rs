//! The canvas with everything on it, and what the mouse and the keyboard do there.

use std::sync::Arc;

use draftnook_doc::kurbo::{Point, Size, Vec2};
use draftnook_doc::{DocumentKind, NodeId};
use draftnook_editor::{Command, PastePlace, Tool};
use draftnook_scene::Scene;
use draftnook_ui::tokens::{self, height, radius, space};
use draftnook_ui::{Theme, context_menu, fonts, rename_field};
use eframe::egui::{
    Area, CursorIcon, Event, Frame, Id, Key, Margin, Order, PointerButton, Pos2, Rect, Response,
    Role, ScrollArea, Sense, Stroke, Ui, WidgetInfo, vec2,
};

use super::EditorApp;
use super::side_panels::LeftPanel;
use crate::canvas::frame_names::{self, FrameName};
use crate::canvas::{agent_marks, board, eyedropper, grid_handles, overlay, rulers, typing};
use crate::panels::{handoff, layers};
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
        if let Some((icon, at)) = self.dropped_icon.take()
            && ui.max_rect().contains(at)
        {
            let at = overlay::canvas_point(ui, at);
            self.place_icon(icon, Some(at));
        }
        let ready = match self.editor.is_dev_mode() {
            true => self.editor.ready_frames().to_vec(),
            false => vec![],
        };
        let prev_hover = self
            .menu_hovered
            .or(self.hovered_in_tree)
            .or(self.hovered_on_canvas);
        // DRAG alone, so that Tab does not stop at the canvas.
        let response = ui.interact(ui.max_rect(), ui.scope_id().with("canvas"), Sense::DRAG);
        self.navigate(ui, &response);
        // Only a press or double click needs label hit testing before the gesture.
        let hit_names = if response.drag_started_by(PointerButton::Primary)
            || ui.input(|input| input.pointer.button_double_clicked(PointerButton::Primary))
        {
            frame_names::layout(ui, marks, &self.editor, &ready, prev_hover)
        } else {
            Vec::new()
        };
        self.read_pointer(ui, &response, &hit_names, escape_is_taken);
        let names = frame_names::layout(ui, marks, &self.editor, &ready, prev_hover);
        let pointer = response
            .hover_pos()
            .map(|pointer| overlay::canvas_point(ui, pointer));
        let mods = overlay::modifiers(ui);
        let pan_mode = self.hand_tool || (mods.space && !self.editor.is_dragging());
        let frame_label_hover = response
            .hover_pos()
            .filter(|_| !pan_mode && !self.editor.is_dragging() && self.editor.tool.selects())
            .and_then(|pos| frame_names::at(&names, pos))
            .map(|name| name.node);
        let canvas_hover = if pan_mode || self.select_layer_menu.is_some() {
            None
        } else {
            frame_label_hover.or_else(|| pointer.and_then(|p| self.editor.hovered_layer(p, mods)))
        };
        self.hovered_on_canvas = canvas_hover;
        let overlay_hover = self.menu_hovered.or(self.hovered_in_tree).or(canvas_hover);
        self.canvas_menu(ui, &response, pointer);
        self.show_select_layer_menu(ui);
        let scene = self.shown_scene(marks);
        if self.is(DocumentKind::Board) && !self.editor.shows_outlines() {
            board::dots(ui, marks, self.editor.view);
        }
        self.canvas.show(ui, &scene, &self.editor);
        frame_names::show(ui, &names);
        overlay::show(ui, marks, &self.editor, pointer, overlay_hover);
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
            if matches!(
                command,
                Command::MoveTool
                    | Command::ScaleTool
                    | Command::FrameTool
                    | Command::SectionTool
                    | Command::PenTool
                    | Command::PencilTool
                    | Command::BucketTool
                    | Command::RectangleTool
                    | Command::EllipseTool
                    | Command::LineTool
                    | Command::ArrowTool
                    | Command::TextTool
                    | Command::PolygonTool
                    | Command::StarTool
                    | Command::StickyTool
                    | Command::RoundedTool
                    | Command::DiamondTool
                    | Command::ConnectorTool
                    | Command::MarkerTool
                    | Command::HighlighterTool
                    | Command::EraserTool
                    | Command::StampTool
                    | Command::TableTool
                    | Command::CodeTool
            ) {
                self.hand_tool = false;
            }
            self.run(ui.ctx(), command);
        }
        self.read_figma_canvas_keys(ui);
        let distance = shortcuts::nudge(ui, [self.settings.step, self.settings.large_step]);
        if distance != Vec2::ZERO {
            self.canvas.nudge(&mut self.editor, distance);
        }
    }

    /// Figma-style canvas keys: H (Hand pan tool), Tab / Shift+Tab (sibling layer),
    /// and Option+1 / Option+2 (Layers / Assets panels).
    fn read_figma_canvas_keys(&mut self, ui: &Ui) {
        if shortcuts::are_blocked(ui) {
            return;
        }
        let no_widget_focus = ui.memory(|memory| memory.focused().is_none());
        let events = ui.input(|input| input.events.clone());
        for event in events {
            let Event::Key {
                key,
                physical_key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if key == Key::H && modifiers.is_none() {
                self.hand_tool = !self.hand_tool;
            } else if key == Key::Tab
                && no_widget_focus
                && !modifiers.command
                && !modifiers.ctrl
                && !modifiers.alt
            {
                let command = match modifiers.shift {
                    true => Command::SelectPrevious,
                    false => Command::SelectNext,
                };
                self.run(ui.ctx(), command);
            } else if modifiers.alt && !modifiers.command && !modifiers.ctrl && !modifiers.shift {
                let place = physical_key.unwrap_or(key);
                if place == Key::Num1 || key == Key::Num1 {
                    let is_open =
                        self.left_panel == Some(LeftPanel::File) && self.variables.is_none();
                    self.left_panel = (!is_open).then_some(LeftPanel::File);
                    self.variables = None;
                } else if (place == Key::Num2 || key == Key::Num2)
                    && self.editor.is_enabled(Command::Variables)
                {
                    let is_open =
                        self.left_panel == Some(LeftPanel::Assets) && self.variables.is_none();
                    self.left_panel = (!is_open).then_some(LeftPanel::Assets);
                    self.variables = None;
                }
            }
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
        let cmd_down = ui.input(|input| input.modifiers.command);
        if is_clicked
            && cmd_down
            && let Some(canvas_pos) = pointer
            && let Some(screen_pos) = response.hover_pos()
        {
            let stack = self.editor.layers_at(canvas_pos);
            if !stack.is_empty() {
                self.select_layer_menu = Some((screen_pos, stack));
                self.menu_hovered = None;
                return;
            }
        }
        let pointer = pointer.filter(|_| is_clicked && !cmd_down);
        if let Some(pointer) = pointer {
            self.select_layer_menu = None;
            self.menu_hovered = None;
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

    /// Figma-style `Cmd+Right-Click` "Select layer" stack popup with live hover preview.
    fn show_select_layer_menu(&mut self, ui: &Ui) {
        let Some((anchor, stack)) = self.select_layer_menu.clone() else {
            self.menu_hovered = None;
            return;
        };
        let mut chosen = None;
        let mut hovered = None;
        let mut close = ui.input(|input| input.key_pressed(Key::Escape));
        let shift = ui.input(|input| input.modifiers.shift);
        let area = Area::new(Id::unique("select_layer_menu"))
            .order(Order::Foreground)
            .fixed_pos(anchor)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                let frame = Frame::new()
                    .fill(self.theme.surface_panel)
                    .stroke(Stroke::new(1.0, self.theme.border_subtle))
                    .corner_radius(radius::MENU)
                    .shadow(self.theme.shadow())
                    .inner_margin(Margin::same(space::XS as i8));
                frame.show(ui, |ui| {
                    ui.set_min_width(196.0);
                    ui.set_max_width(280.0);
                    ui.horizontal(|ui| {
                        ui.add_space(space::S);
                        ui.weak("Select layer");
                    });
                    ui.add_space(space::XXS);
                    ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for id in &stack {
                            let Some(node) = self.editor.document().node(*id) else {
                                continue;
                            };
                            let size = vec2(ui.available_width(), height::CONTROL);
                            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                            let is_selected = self.editor.selection().contains(id);
                            if response.hovered() {
                                hovered = Some(*id);
                                ui.painter().rect_filled(
                                    rect,
                                    radius::CONTROL,
                                    self.theme.surface_field,
                                );
                            } else if is_selected {
                                ui.painter().rect_filled(
                                    rect,
                                    radius::CONTROL,
                                    self.theme.surface_selected,
                                );
                            }
                            let icon_pos = rect.left_center() + vec2(space::S + 8.0, 0.0);
                            ui.painter().text(
                                icon_pos,
                                eframe::egui::Align2::CENTER_CENTER,
                                char::from(layers::icon(self.editor.document(), *id)),
                                fonts::icon_font(fonts::size::ICON),
                                layers::icon_color(&self.theme, self.editor.document(), *id),
                            );
                            let text_pos = rect.left_center()
                                + vec2(space::S + fonts::size::ICON + space::S, 0.0);
                            let name = node.name.replace('\n', " ");
                            let font = if is_selected {
                                fonts::medium(fonts::size::BODY)
                            } else {
                                fonts::regular(fonts::size::BODY)
                            };
                            ui.painter().text(
                                text_pos,
                                eframe::egui::Align2::LEFT_CENTER,
                                name,
                                font,
                                self.theme.text_primary,
                            );
                            if response.clicked() {
                                chosen = Some(*id);
                            }
                        }
                    });
                });
            });
        let clicked_outside = ui.input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !area.response.rect.contains(pos))
        });
        close |= clicked_outside;
        self.menu_hovered = hovered;
        if let Some(id) = chosen {
            if shift {
                self.editor.toggle(id);
            } else {
                self.editor.select(id);
            }
            close = true;
        }
        if close {
            self.select_layer_menu = None;
            self.menu_hovered = None;
        }
    }

    fn read_pointer(
        &mut self,
        ui: &Ui,
        response: &Response,
        names: &[FrameName],
        escape_is_taken: bool,
    ) {
        let modifiers = overlay::modifiers(ui);
        let space_down = ui.input(|input| input.key_down(Key::Space));
        let pan_mode = (space_down && !self.editor.is_dragging()) || self.hand_tool;
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        let is_blocked = shortcuts::are_blocked(ui) && !typing::has_focus(ui);
        if escape && !escape_is_taken && !is_blocked && self.select_layer_menu.is_none() {
            self.hand_tool = false;
            self.editor.cancel();
        }
        if !pan_mode {
            if self.editor.is_duplicating() {
                ui.ctx().set_cursor_icon(CursorIcon::Copy);
            } else if let Some(pointer) = response.hover_pos() {
                let canvas_pos = overlay::canvas_point(ui, pointer);
                if self.editor.is_in_text(canvas_pos) {
                    ui.ctx().set_cursor_icon(CursorIcon::Text);
                } else if let Some(direction) = self.editor.resize_direction(canvas_pos) {
                    ui.ctx().set_cursor_icon(resize_cursor(direction));
                } else if modifiers.alt
                    && !self.editor.is_dragging()
                    && self
                        .editor
                        .hovered_layer(canvas_pos, modifiers)
                        .is_some_and(|id| self.editor.selection().contains(&id))
                {
                    ui.ctx().set_cursor_icon(CursorIcon::Copy);
                }
            }
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            // The window can lose the pointer without a release, for example to a dialog.
            if self.editor.is_dragging() {
                self.editor.cancel();
            }
            if response.hovered() && !self.editor.tool.selects() && !pan_mode {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            return;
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
        if response.drag_started_by(PointerButton::Primary) && !pan_mode {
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
            self.canvas.pointer_up(&mut self.editor);
        }
        if double_click && name.is_none() && !pan_mode {
            self.editor.double_click(pointer);
        }
        if ui.input(|input| input.pointer.button_triple_clicked(PointerButton::Primary)) {
            self.editor.triple_click();
        }
    }

    /// Pans with the scroll wheel, the middle mouse button, Space+drag, or the Hand tool (H).
    /// Zooms with ⌘/Ctrl and the scroll wheel, or by pinching on a touchpad.
    fn navigate(&mut self, ui: &Ui, response: &Response) {
        let pan_mode = (ui.input(|input| input.key_down(Key::Space)) && !self.editor.is_dragging())
            || self.hand_tool;
        let mut distance = eframe::egui::Vec2::ZERO;
        if response.dragged_by(PointerButton::Middle)
            || (pan_mode && response.dragged_by(PointerButton::Primary))
        {
            distance += response.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if pan_mode && response.hovered() {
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
