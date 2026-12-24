//! The pages of the document (CAN-6).

use draftnook_doc::PageId;
use draftnook_editor::{Command, Editor};
use draftnook_ui::tokens::height;
use draftnook_ui::{
    ButtonKind, Icon, RowAction, Theme, TreeRow, button, context_menu, disclosure, rename_field,
    tree_row,
};
use eframe::egui::{Stroke, Ui};

use crate::menus;

#[derive(Default)]
pub struct PageList {
    /// Closed, only the field with the current page is there.
    is_open: bool,
    renaming: Option<(PageId, String)>,
    dragged: Option<PageId>,
}

impl PageList {
    /// Opens the name of the current page for typing.
    pub fn rename_current(&mut self, editor: &Editor) {
        let page = editor.document().page(editor.page());
        self.renaming = page.map(|page| (page.id, page.name.clone()));
        self.is_open = true;
    }

    /// Returns what was chosen in the menu of a page.
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor) -> Option<Command> {
        let pages = editor.document().pages();
        let index = pages.iter().position(|page| page.id == editor.page());
        let name = index.map_or("", |index| &pages[index].name);
        let number = index.map_or(0, |index| index + 1);
        let place = format!("Page {number} of {}", pages.len());
        let field = disclosure(ui, theme, Icon::File, "Page", (name, &place), self.is_open);
        if field.clicked() {
            self.is_open = !self.is_open;
        }
        if !self.is_open {
            return None;
        }
        // The list is not a popup: egui only shows one of them, and the menu of a page
        // would close it.
        let command = ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let top = ui.cursor().top();
            // A copy, because clicking a row can change the list.
            let pages: Vec<_> = editor
                .document()
                .pages()
                .iter()
                .map(|page| page.id)
                .collect();
            let mut command = None;
            for page in &pages {
                command = command.or(self.row(ui, theme, editor, *page));
            }
            self.drop(ui, theme, editor, &pages, top);
            command
        });
        if editor.is_enabled(Command::AddPage)
            && button(ui, theme, "Add page", ButtonKind::Secondary).clicked()
        {
            editor.add_page();
        }
        command.inner
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &mut Editor,
        id: PageId,
    ) -> Option<Command> {
        let page = editor.document().page(id)?;
        let action = |icon, name| RowAction {
            icon,
            name,
            active: false,
        };
        let actions = [
            action(Icon::Copy, "Duplicate page"),
            action(Icon::Trash2, "Delete page"),
        ];
        // The last page cannot be deleted.
        let count = match editor.document().pages().len() {
            _ if editor.is_dev_mode() => 0,
            1 => 1,
            _ => 2,
        };
        let content = TreeRow {
            name: &page.name,
            icon: Icon::File,
            icon_color: theme.text_muted,
            depth: 0,
            open: None,
            selected: editor.page() == id,
            masked: false,
            muted: false,
            actions: &actions[..count],
        };
        let name = page.name.clone();
        let result = ui.push_id(id, |ui| tree_row(ui, theme, &content)).inner;
        if let Some((page, name)) = &mut self.renaming
            && *page == id
        {
            if rename_field(ui, theme, "Page name", name, result.text)
                && let Some((page, name)) = self.renaming.take()
            {
                editor.rename_page(page, &name);
            }
            return None;
        }
        match result.action {
            Some(0) => editor.duplicate_page(id),
            Some(_) => editor.delete_page(id),
            None if result.response.clicked() && editor.is_dev_mode() => editor.show_page(id),
            None if editor.is_dev_mode() => {}
            None if result.response.double_clicked() => self.renaming = Some((id, name)),
            None if result.response.clicked() => editor.show_page(id),
            None if result.response.drag_started() => self.dragged = Some(id),
            None => {}
        }
        let is_clicked = result.response.secondary_clicked();
        if is_clicked {
            // The commands always mean the page that is shown.
            editor.show_page(id);
        }
        let sections = menus::sections(editor, menus::PAGE);
        context_menu(ui, theme, &result.response, is_clicked, &sections)
    }

    fn drop(&mut self, ui: &Ui, theme: &Theme, editor: &mut Editor, pages: &[PageId], top: f32) {
        let (Some(page), Some(pointer)) = (self.dragged, ui.input(|i| i.pointer.latest_pos()))
        else {
            return;
        };
        let gap = ((pointer.y - top) / height::CONTROL).round();
        let gap = gap.clamp(0.0, pages.len() as f32) as usize;
        if ui.input(|input| input.pointer.primary_down()) {
            let y = top + gap as f32 * height::CONTROL;
            let stroke = Stroke::new(2.0, theme.accent_line);
            ui.painter().hline(ui.max_rect().x_range(), y, stroke);
            return;
        }
        self.dragged = None;
        // Behind its old place, everything moves up by one.
        let old = pages.iter().position(|other| *other == page).unwrap_or(0);
        editor.move_page(page, gap - usize::from(gap > old));
    }
}
