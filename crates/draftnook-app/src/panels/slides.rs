//! The slides of a deck, as small pictures (DCK-1).

use draftnook_doc::{NodeId, SLIDE_SIZE};
use draftnook_editor::{Command, Editor};
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{Icon, Theme, context_menu, fonts, icon_button, right_end, text_area};
use eframe::egui::{
    Align2, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};

use crate::menus;
use crate::previews::Previews;

/// The room for the number of a slide.
const NUMBER_WIDTH: f32 = 24.0;

#[derive(Default)]
pub struct SlideList {
    dragged: Option<NodeId>,
}

impl SlideList {
    /// Returns what was chosen here.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &mut Editor,
        previews: &mut Previews,
    ) -> Option<Command> {
        let mut command = None;
        let buttons = |ui: &mut Ui| {
            for (icon, wanted) in [
                (Icon::LayoutGrid, Command::ZoomFit),
                (Icon::Plus, Command::AddSlide),
            ] {
                let info = wanted.info();
                let shortcut = Some(info.shortcut());
                if icon_button(ui, theme, icon, info.name, shortcut, false).clicked() {
                    command = Some(wanted);
                }
            }
        };
        ui.horizontal(|ui| right_end(ui, buttons));
        let slides = editor.document().slides();
        let current = editor.current_slide();
        ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = space::S;
            let mut rows = vec![];
            for (index, slide) in slides.iter().enumerate() {
                let width = ui.available_width();
                let height = (width - NUMBER_WIDTH) * (SLIDE_SIZE.height / SLIDE_SIZE.width) as f32;
                let (row, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                rows.push(row);
                let is_current = current == Some(*slide);
                let chosen = self.row(
                    ui,
                    theme,
                    editor,
                    previews,
                    (*slide, index, row, is_current),
                );
                command = command.or(chosen);
            }
            self.drop(ui, theme, editor, &slides, &rows);
        });
        command
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &mut Editor,
        previews: &mut Previews,
        (slide, index, row, is_current): (NodeId, usize, Rect, bool),
    ) -> Option<Command> {
        let id = ui.scope_id().with(slide);
        let response = ui.interact(row, id, Sense::click_and_drag());
        let name = format!("Slide {}", index + 1);
        response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_current, &name));
        let color = match is_current {
            true => theme.text_primary,
            false => theme.text_muted,
        };
        let number = (index + 1).to_string();
        let font = fonts::regular(fonts::size::LABEL);
        ui.painter()
            .text(row.left_top(), Align2::LEFT_TOP, number, font, color);
        let picture = row.with_min_x(row.left() + NUMBER_WIDTH);
        if ui.is_rect_visible(picture) {
            previews.draw_slide(ui, editor, slide, picture);
        }
        let stroke = match is_current || response.has_focus() {
            true => Stroke::new(2.0, theme.accent_line),
            false => Stroke::new(1.0, theme.border_strong),
        };
        ui.painter()
            .rect_stroke(picture, radius::CONTROL, stroke, StrokeKind::Inside);
        if response.clicked() {
            editor.show_slide(slide);
        }
        if response.drag_started() {
            self.dragged = Some(slide);
        }
        let is_clicked = response.secondary_clicked();
        if is_clicked {
            editor.show_slide(slide);
        }
        let sections = menus::sections(editor, menus::SLIDE);
        context_menu(ui, theme, &response, is_clicked, &sections)
    }

    fn drop(
        &mut self,
        ui: &Ui,
        theme: &Theme,
        editor: &mut Editor,
        slides: &[NodeId],
        rows: &[Rect],
    ) {
        let (Some(slide), Some(pointer)) = (self.dragged, ui.input(|i| i.pointer.latest_pos()))
        else {
            return;
        };
        let above = rows.iter().filter(|row| row.center().y < pointer.y);
        let gap = above.count();
        if ui.input(|input| input.pointer.primary_down()) {
            let y = match rows.get(gap) {
                Some(row) => row.top() - space::S / 2.0,
                None => rows.last().map_or(0.0, |row| row.bottom() + space::S / 2.0),
            };
            let stroke = Stroke::new(2.0, theme.accent_line);
            ui.painter().hline(ui.max_rect().x_range(), y, stroke);
            return;
        }
        self.dragged = None;
        // Behind its old place, everything moves up by one.
        let old = slides.iter().position(|other| *other == slide);
        let old = old.unwrap_or(0);
        editor.move_slide(slide, gap - usize::from(gap > old));
    }
}

/// What to say while the current slide is shown (DCK-2).
pub fn notes(ui: &mut Ui, theme: &Theme, editor: &mut Editor) {
    let Some(slide) = editor.current_slide() else {
        return;
    };
    let node = editor.document().node(slide);
    let mut notes = node.map_or(String::new(), |node| node.notes.clone());
    // Each slide has its own caret.
    let response = ui.push_id(slide, |ui| {
        text_area(ui, theme, "Speaker notes", &mut notes)
    });
    if response.inner.changed() {
        editor.write_notes(slide, notes);
    }
    if !response.inner.has_focus() {
        editor.finish_notes();
    }
}
