//! The files of the library as cards, and its trash.

use std::cmp::Reverse;
use std::path::Path;
use std::time::SystemTime;

use draftnook_doc::DocumentKind;
use draftnook_library::{Entry, Listing, Trashed, matches, name};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ButtonKind, Card, CardResponse, Icon, Theme, button, card, card_height, dropdown, fonts,
    icon_button, icon_segments, large_button, right_end, table_row,
};
use eframe::egui::{Key, Label, Response, RichText, ScrollArea, Sense, Ui, Vec2, vec2};

use super::{Action, LibraryScreen, Place, Request, Scanned};
use crate::ago::ago;

/// The columns on the right of a row.
const DATE_WIDTH: f32 = 160.0;
const SIZE_WIDTH: f32 = 80.0;
/// Cards are at least this wide.
const CARD_WIDTH: f32 = 220.0;
/// The space between cards.
const CARD_GAPS: Vec2 = vec2(20.0, 28.0);
const ORDER_WIDTH: f32 = 88.0;
/// All buttons of the header, with the text of "Open other file…". In a narrow one, the
/// buttons for a board and a deck have only an icon.
const BUTTONS: f32 = 534.0;
const NARROW_BUTTONS: f32 = 378.0;
/// The button of a file in the trash, with the space on its left.
const RESTORE_WIDTH: f32 = 76.0;
/// Below this width, the title has its own line, and only the main button has a text.
const WIDE_HEADER: f32 = 560.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Grid,
    List,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Order {
    Newest,
    Name,
}

/// A design or a folder.
struct Item<'a> {
    path: &'a Path,
    /// `None` for a folder.
    entry: Option<&'a Entry>,
}

impl LibraryScreen {
    pub(super) fn files(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: &Path,
        listing: Option<&Scanned>,
    ) -> Option<Action> {
        let mut action = self.header(ui, theme, root);
        ui.add_space(space::L);
        let is_trash = self.place == Place::Trash && self.search.is_empty();
        let (text, items) = match listing {
            None => ("Reading the folder…".to_owned(), vec![]),
            Some((Ok(listing), _)) if !is_trash => {
                let items = self.items(root, listing);
                (count_text(&items), items)
            }
            Some(_) => (String::new(), vec![]),
        };
        self.looks(ui, theme, &text, !items.is_empty());
        ui.add_space(space::S);
        let listing = match listing {
            None => return action,
            Some((Err(error), _)) => {
                let text = format!("The library folder could not be read. {error}");
                ui.label(RichText::new(text).color(theme.status_danger));
                if button(ui, theme, "Choose another folder", ButtonKind::Secondary).clicked() {
                    action = Some(Action::Ask(Request::ChooseFolder));
                }
                return action;
            }
            Some((Ok(_), trashed)) if is_trash => {
                return action.or(self.trash(ui, theme, trashed));
            }
            Some((Ok(listing), _)) => listing,
        };
        for problem in &listing.problems {
            ui.label(RichText::new(problem).color(theme.status_danger));
        }
        if items.is_empty() {
            let (title, hint) = match &self.place {
                _ if !self.search.is_empty() => ("Nothing found", ""),
                Place::Recent => ("Nothing opened yet", ""),
                Place::Starred => ("No stars yet", "A click on the star of a design adds one."),
                _ => ("No designs yet", "“New design” creates one here."),
            };
            ui.label(title);
            ui.weak(hint);
            return action;
        }
        if let Some(selected) = &self.selected
            && self.renaming.is_none()
            && ui.input(|input| input.key_pressed(Key::F2))
        {
            action = Some(Action::StartRenaming(selected.clone()));
        }
        if self.renaming.is_none()
            && !ui.ctx().text_edit_focused()
            && ui.input(|input| input.key_pressed(Key::Delete))
        {
            action = self.selected.take().map(Action::Discard).or(action);
        }
        action.or(self.items_area(ui, theme, root, &items))
    }

    /// The path to this place, and buttons that are always possible.
    fn header(&mut self, ui: &mut Ui, theme: &Theme, root: &Path) -> Option<Action> {
        let mut action = None;
        let is_narrow = ui.available_width() < WIDE_HEADER;
        if is_narrow {
            action = ui.horizontal(|ui| self.path(ui, theme, root)).inner;
        }
        ui.horizontal(|ui| {
            if !is_narrow {
                action = self.path(ui, theme, root);
            }
            // In a small window, the title needs the room of the text.
            let is_short = ui.available_width() < if is_narrow { NARROW_BUTTONS } else { BUTTONS };
            right_end(ui, |ui| {
                if let Place::Folder(folder) = &self.place
                    && icon_button(ui, theme, Icon::FolderPlus, "Add folder", None, false).clicked()
                {
                    action = Some(Action::NewFolder(folder.clone()));
                }
                let (icon, name) = (Icon::Folder, "Open other file…");
                let open = match is_short {
                    true => icon_button(ui, theme, icon, name, None, false),
                    false => large_button(ui, theme, icon, name, ButtonKind::Quiet),
                };
                if open.clicked() {
                    action = Some(Action::Ask(Request::OpenOther));
                }
                for (kind, name) in [
                    (DocumentKind::Deck, "New deck"),
                    (DocumentKind::Board, "New board"),
                ] {
                    let icon = kind_icon(kind);
                    let new = match is_narrow {
                        true => icon_button(ui, theme, icon, name, None, false),
                        false => large_button(ui, theme, icon, name, ButtonKind::Secondary),
                    };
                    if new.clicked() {
                        action = Some(Action::Ask(Request::New(kind)));
                    }
                }
                if large_button(ui, theme, Icon::Plus, "New design", ButtonKind::Primary).clicked()
                {
                    action = Some(Action::Ask(Request::New(DocumentKind::Design)));
                }
            });
        });
        action
    }

    /// The folders around this one. A click leads back to them.
    fn path(&self, ui: &mut Ui, theme: &Theme, root: &Path) -> Option<Action> {
        let title =
            |text: String| RichText::new(text).font(fonts::semibold(fonts::size::SCREEN_TITLE));
        let folder = match &self.place {
            Place::Folder(folder) if self.search.is_empty() => folder,
            place => {
                let text = match place {
                    _ if !self.search.is_empty() => "Search",
                    Place::Recent => "Recent",
                    Place::Starred => "Starred",
                    Place::Trash => "Trash",
                    _ => "All designs",
                };
                ui.label(title(text.to_owned()));
                return None;
            }
        };
        let mut action = None;
        // From the inside to the outside, without the library itself.
        let around = folder.ancestors().skip(1).take_while(|path| *path != root);
        let mut around: Vec<_> = around.collect();
        around.reverse();
        let mut link = |ui: &mut Ui, text, place| {
            let text = title(text).color(theme.text_muted);
            if ui.add(Label::new(text).sense(Sense::click())).clicked() {
                action = Some(Action::Show(place));
            }
            ui.weak("›");
        };
        link(ui, "All designs".to_owned(), Place::All);
        for path in around {
            link(ui, name(path), Place::Folder(path.to_owned()));
        }
        ui.label(title(name(folder)));
        action
    }

    /// What this place contains, in order.
    fn items<'a>(&self, root: &Path, listing: &'a Listing) -> Vec<Item<'a>> {
        let is_searching = !self.search.is_empty();
        let is_here = |path: &Path| match &self.place {
            // The search covers the whole library.
            _ if is_searching => matches(root, path, &self.search),
            Place::Folder(folder) => path.parent() == Some(folder),
            Place::Recent => self.index.recency(root, path).is_some(),
            Place::Starred => self.index.is_starred(root, path),
            Place::All | Place::Trash => true,
        };
        let mut entries: Vec<_> = listing.files.iter().collect();
        entries.retain(|entry| is_here(&entry.path));
        match self.order {
            _ if self.place == Place::Recent && !is_searching => {
                entries.sort_by_key(|entry| self.index.recency(root, &entry.path));
            }
            Order::Newest => entries.sort_by_key(|entry| Reverse(entry.modified)),
            Order::Name => entries.sort_by_key(|entry| entry.name().to_lowercase()),
        }
        let shows_folders = is_searching || matches!(self.place, Place::Folder(_));
        let folders = listing.folders.iter();
        let folders = folders.filter(|path| shows_folders && is_here(path));
        let folders = folders.map(|path| Item { path, entry: None });
        let files = entries.into_iter().map(|entry| Item {
            path: &entry.path,
            entry: Some(entry),
        });
        folders.chain(files).collect()
    }

    /// Only a list, because deleted designs cannot be opened.
    fn trash(&mut self, ui: &mut Ui, theme: &Theme, trashed: &[Trashed]) -> Option<Action> {
        if trashed.is_empty() {
            ui.label("The trash is empty");
            return None;
        }
        let mut action = None;
        if button(ui, theme, "Empty trash", ButtonKind::Danger).clicked() {
            action = Some(Action::EmptyTrash);
        }
        ui.add_space(space::S);
        let now = SystemTime::now();
        let area = ScrollArea::vertical().auto_shrink(false);
        ui.spacing_mut().item_spacing.y = 0.0;
        area.show_rows(ui, height::CONTROL, trashed.len(), |ui, rows| {
            for trashed in &trashed[rows] {
                let folder = trashed.original.parent().unwrap_or(Path::new(""));
                let columns = [
                    (&*folder.to_string_lossy(), DATE_WIDTH),
                    (
                        &*format!("deleted {}", ago(trashed.deleted, now)),
                        2.0 * SIZE_WIDTH + space::XL,
                    ),
                ];
                let name = name(&trashed.path);
                let row = ui.push_id(&trashed.path, |ui| {
                    ui.horizontal(|ui| {
                        let size = vec2(ui.available_width() - RESTORE_WIDTH, height::CONTROL);
                        ui.allocate_ui(size, |ui| table_row(ui, theme, &name, &columns, false));
                        let restore =
                            |ui: &mut Ui| button(ui, theme, "Restore", ButtonKind::Secondary);
                        right_end(ui, restore).clicked()
                    })
                    .inner
                });
                if row.inner {
                    action = Some(Action::Restore(trashed.clone()));
                }
            }
        });
        action
    }

    /// The line above the files. Without files, only reading the folders again makes sense.
    fn looks(&mut self, ui: &mut Ui, theme: &Theme, text: &str, has_files: bool) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(text).font(fonts::semibold(fonts::size::BODY)));
            right_end(ui, |ui| {
                let name = "Read the folders again";
                if icon_button(ui, theme, Icon::RefreshCw, name, Some("F5"), false).clicked() {
                    self.refresh();
                }
                // Recent designs have an order of their own.
                if has_files && (self.place != Place::Recent || !self.search.is_empty()) {
                    let mut order = Some(self.order);
                    let orders = [(Order::Newest, "Newest"), (Order::Name, "Name")];
                    ui.allocate_ui(vec2(ORDER_WIDTH, height::CONTROL), |ui| {
                        if dropdown(ui, theme, "Order", &mut order, &orders) {
                            self.order = order.unwrap_or(self.order);
                        }
                    });
                }
                if has_files {
                    let looks = [
                        (Look::Grid, (Icon::LayoutGrid, "Grid")),
                        (Look::List, (Icon::List, "List")),
                    ];
                    icon_segments(ui, theme, &mut self.look, &looks);
                }
            });
        });
    }

    fn items_area(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: &Path,
        items: &[Item],
    ) -> Option<Action> {
        let available = ui.available_width();
        let columns = match self.look {
            Look::Grid => {
                ((available + CARD_GAPS.x) / (CARD_WIDTH + CARD_GAPS.x)).max(1.0) as usize
            }
            Look::List => 1,
        };
        let gaps = (columns - 1) as f32 * CARD_GAPS.x;
        let width = (available - gaps) / columns as f32;
        let (row_height, gap) = match self.look {
            Look::Grid => (card_height(width), CARD_GAPS.y),
            Look::List => (height::CONTROL, 0.0),
        };
        ui.spacing_mut().item_spacing = vec2(CARD_GAPS.x, gap);
        let area = ScrollArea::vertical().auto_shrink(false);
        let rows = items.len().div_ceil(columns);
        let mut action = None;
        area.show_rows(ui, row_height, rows, |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    for item in items.iter().skip(row * columns).take(columns) {
                        let result =
                            ui.push_id(item.path, |ui| self.item(ui, theme, root, item, width));
                        action = action.take().or(result.inner);
                    }
                });
            }
        });
        action
    }

    fn item(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: &Path,
        item: &Item,
        width: f32,
    ) -> Option<Action> {
        let CardResponse {
            response,
            star_clicked,
            name: name_area,
        } = self.draw(ui, theme, root, item, width);
        if self.is_renaming(item.path) {
            return self.rename_field(ui, theme, name_area);
        }
        if star_clicked {
            let is_starred = self.index.is_starred(root, item.path);
            return Some(Action::Star(item.path.to_owned(), !is_starred));
        }
        if response.clicked() || response.gained_focus() {
            self.selected = Some(item.path.to_owned());
        }
        if response.drag_started() {
            self.dragged = Some(item.path.to_owned());
        }
        if response.secondary_clicked() {
            self.selected = Some(item.path.to_owned());
        }
        let chosen = self.menu(ui, theme, &response, item.path, item.entry.is_some());
        if chosen.is_some() {
            return chosen;
        }
        if item.entry.is_none()
            && let Some(action) = self.drop_target(ui, theme, response.rect, item.path)
        {
            return Some(action);
        }
        let is_opened = is_opened(&response);
        is_opened.then(|| match item.entry {
            Some(_) => Action::Ask(Request::Open(item.path.to_owned())),
            None => Action::Show(Place::Folder(item.path.to_owned())),
        })
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: &Path,
        item: &Item,
        width: f32,
    ) -> CardResponse {
        let name = name(item.path);
        let selected = self.selected.as_deref() == Some(item.path);
        let date = item
            .entry
            .map(|entry| ago(entry.modified, SystemTime::now()));
        let date = date.unwrap_or_default();
        match self.look {
            Look::Grid => {
                let folder = item.path.parent().filter(|folder| *folder != root);
                let detail = match folder {
                    Some(folder) if self.place != Place::Folder(folder.to_owned()) => {
                        let folder = draftnook_library::name(folder);
                        match date.is_empty() {
                            true => format!("In {folder}"),
                            false => format!("{date} in {folder}"),
                        }
                    }
                    _ => date,
                };
                let star = item.entry.map(|_| self.index.is_starred(root, item.path));
                let preview = item
                    .entry
                    .and_then(|entry| self.thumbnails.get(ui.ctx(), entry));
                let kind = preview.map_or(DocumentKind::Design, |preview| preview.kind);
                let content = Card {
                    name: &name,
                    detail: &detail,
                    picture: preview.and_then(|preview| preview.picture.as_ref()),
                    icon: item.entry.map_or(Icon::Folder, |_| kind_icon(kind)),
                    selected,
                    star,
                };
                card(ui, theme, width, &content)
            }
            Look::List => {
                let size = item
                    .entry
                    .map_or("Folder".to_owned(), |entry| size_text(entry.size));
                let columns = [(date.as_str(), DATE_WIDTH), (size.as_str(), SIZE_WIDTH)];
                let (response, name) = table_row(ui, theme, &name, &columns, selected);
                CardResponse {
                    response,
                    star_clicked: false,
                    name,
                }
            }
        }
    }
}

fn kind_icon(kind: DocumentKind) -> Icon {
    match kind {
        DocumentKind::Design => Icon::File,
        DocumentKind::Board => Icon::Workflow,
        DocumentKind::Deck => Icon::Presentation,
    }
}

/// How many there are, like "2 folders, 12 files". Boards and decks are files as well.
fn count_text(items: &[Item]) -> String {
    let files = items.iter().filter(|item| item.entry.is_some()).count();
    let counts = [(items.len() - files, "folder"), (files, "file")];
    let texts = counts.iter().filter(|(count, _)| *count > 0);
    let texts = texts.map(|(count, name)| match count {
        1 => format!("1 {name}"),
        _ => format!("{count} {name}s"),
    });
    texts.collect::<Vec<_>>().join(", ")
}

/// A double click, or Enter with the keyboard focus.
fn is_opened(response: &Response) -> bool {
    let is_mouse = response.ctx.input(|input| input.pointer.any_click());
    response.double_clicked() || (response.clicked() && !is_mouse)
}

fn size_text(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} KB", bytes.div_ceil(1000)),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_files_are_counted_apart() {
        let folder = Item {
            path: Path::new("Clients"),
            entry: None,
        };
        let entry = Entry {
            path: "A.dnk".into(),
            modified: SystemTime::now(),
            size: 1,
            is_local: true,
        };
        let file = || Item {
            path: &entry.path,
            entry: Some(&entry),
        };
        assert_eq!(count_text(&[]), "");
        assert_eq!(count_text(&[file(), file()]), "2 files");
        assert_eq!(count_text(&[folder, file()]), "1 folder, 1 file");
    }
}
