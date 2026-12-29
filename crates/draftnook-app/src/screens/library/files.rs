//! The files of the library as cards, Google Drive designs, and trash.

use std::cmp::Reverse;
use std::path::Path;
use std::time::SystemTime;

use draftnook_doc::DocumentKind;
use draftnook_library::{Entry, Listing, Trashed, matches, name};
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{
    ButtonKind, Card, CardResponse, Icon, Theme, button, card, card_height, draw_with_font,
    drop_shadow, dropdown, focus_ring, fonts, hover_t, icon_button, icon_segments, large_button,
    lerp_color, pointing, press_t, right_end, table_row, top_sheen,
};
use eframe::egui::{
    Align, Align2, Color32, Frame, Key, Layout, Margin, Rect, Response, RichText, Role, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use super::{Action, LibraryScreen, Place, Request, Scanned};
use crate::ago::ago;
use crate::google_drive::{DriveFile, GoogleDrive};

/// The columns on the right of a row.
const DATE_WIDTH: f32 = 160.0;
const SIZE_WIDTH: f32 = 88.0;
/// Cards are at least this wide.
const CARD_WIDTH: f32 = 224.0;
/// The space between cards.
const CARD_GAPS: Vec2 = vec2(20.0, 28.0);
const ORDER_WIDTH: f32 = 108.0;
/// Width below which the open button collapses to an icon.
const COMPACT_HEADER: f32 = 440.0;
/// Height of each item row in the redesigned Trash view.
const TRASH_ROW_HEIGHT: f32 = 64.0;
const TRASH_BADGE_SIDE: f32 = 36.0;
/// Below this width, the quick-create tiles hide their subtitles so text never clips.
const WIDE_HEADER: f32 = 680.0;
const TILE_HEIGHT: f32 = 74.0;
const COMPACT_TILE_HEIGHT: f32 = 48.0;
const TILE_BADGE: f32 = 36.0;
const COMPACT_TILE_BADGE: f32 = 28.0;
const LIST_ROW_HEIGHT: f32 = 36.0;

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
        root: Option<&Path>,
        listing: Option<&Scanned>,
        drive: &GoogleDrive,
    ) -> Option<Action> {
        if self.place == Place::GoogleDrive {
            return self.google_drive_view(ui, theme, drive);
        }
        let Some(root) = root else {
            return self.google_drive_view(ui, theme, drive);
        };
        if self.place == Place::Trash {
            return self.trash_view(ui, theme, root, listing, drive);
        }
        let mut action = self.header(ui, theme, Some(root), drive);
        let show_create = self.search.is_empty();
        if show_create {
            ui.add_space(space::M);
            action = action.or(create_strip(ui, theme, false));
            ui.add_space(space::L);
        } else {
            ui.add_space(space::L);
        }
        let (text, items) = match listing {
            None => ("Reading the folder…".to_owned(), vec![]),
            Some((Ok(listing), _)) => {
                let items = self.items(root, listing);
                (count_text(&items), items)
            }
            Some(_) => (String::new(), vec![]),
        };
        if self.looks(ui, theme, &text, !items.is_empty(), false) {
            self.refresh();
        }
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
            Some((Ok(listing), _)) => listing,
        };
        for problem in &listing.problems {
            ui.label(RichText::new(problem).color(theme.status_danger));
        }
        if items.is_empty() {
            return action.or(self.empty_state(ui, theme));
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

    /// Shows `.dnk` designs strictly inside the scoped `Draftnook` folder in Google Drive.
    fn google_drive_view(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        drive: &GoogleDrive,
    ) -> Option<Action> {
        let mut action = self.header(ui, theme, None, drive);
        if !drive.is_connected() {
            ui.add_space(space::L);
            return action.or(drive_connect_card(ui, theme, drive));
        }
        if self.search.is_empty() {
            ui.add_space(space::M);
            action = action.or(create_strip(ui, theme, true));
            ui.add_space(space::L);
        } else {
            ui.add_space(space::L);
        }

        let query = self.search.trim().to_ascii_lowercase();
        let mut files: Vec<&DriveFile> = drive
            .files()
            .iter()
            .filter(|file| query.is_empty() || file.name.to_ascii_lowercase().contains(&query))
            .collect();
        match self.order {
            Order::Newest => files.sort_by_key(|file| Reverse(file.modified)),
            Order::Name => files.sort_by_key(|file| file.stem().to_ascii_lowercase()),
        }

        let count_label = if drive.is_listing() && files.is_empty() {
            format!("Reading \"{}\" in Google Drive…", drive.config.folder_name)
        } else {
            let count = match files.len() {
                0 => "0 designs".to_owned(),
                1 => "1 design".to_owned(),
                n => format!("{n} designs"),
            };
            let scope = match drive.account_email() {
                Some(email) => format!("{count} in {} · {email}", drive.config.folder_name),
                None => format!("{count} in {}", drive.config.folder_name),
            };
            if drive.is_listing() {
                format!("{scope} · Refreshing…")
            } else {
                scope
            }
        };
        if self.looks(ui, theme, &count_label, !files.is_empty(), true)
            || ui.input(|input| input.key_pressed(Key::F5))
        {
            action = Some(Action::Ask(Request::RefreshDriveFiles));
        }
        ui.add_space(space::S);

        if files.is_empty() {
            if drive.is_listing() {
                return action;
            }
            let (icon, title, hint, cta) = if !self.search.is_empty() {
                (
                    Icon::Files,
                    "No matching Google Drive designs",
                    "Try a different search term or clear the filter.",
                    Some(("Clear search", false)),
                )
            } else {
                (
                    Icon::Cloud,
                    "No .dnk designs in Draftnook yet",
                    "New or saved designs sync automatically into your scoped Draftnook folder in Google Drive.",
                    Some(("New design", true)),
                )
            };
            return action.or(centered_empty_card(ui, theme, icon, title, hint, |ui| {
                if let Some((label, create)) = cta {
                    if create {
                        if large_button(ui, theme, Icon::Plus, label, ButtonKind::Primary).clicked()
                        {
                            return Some(Action::Ask(Request::NewInDrive(DocumentKind::Design)));
                        }
                    } else if button(ui, theme, label, ButtonKind::Secondary).clicked() {
                        self.search.clear();
                    }
                }
                None
            }));
        }

        let now = SystemTime::now();
        let available = ui.available_width();
        let columns = match self.look {
            Look::Grid => {
                ((available + CARD_GAPS.x) / (CARD_WIDTH + CARD_GAPS.x)).max(1.0) as usize
            }
            Look::List => 1,
        };
        let gaps = (columns - 1) as f32 * CARD_GAPS.x;
        let width = (available - gaps) / columns as f32;
        if self.look == Look::List {
            list_header(ui, theme);
        }
        let (row_height, gap) = match self.look {
            Look::Grid => (card_height(width), CARD_GAPS.y),
            Look::List => (LIST_ROW_HEIGHT, space::XXS),
        };
        ui.spacing_mut().item_spacing = vec2(CARD_GAPS.x, gap);
        let area = ScrollArea::vertical().auto_shrink(false);
        let rows = files.len().div_ceil(columns);
        let downloading = drive.downloading_id();
        area.show_rows(ui, row_height, rows, |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    for file in files.iter().skip(row * columns).take(columns) {
                        let is_opening = downloading == Some(file.id.as_str());
                        let date = file
                            .modified
                            .map(|at| ago(at, now))
                            .unwrap_or_else(|| "In Google Drive".to_owned());
                        let detail = if is_opening {
                            "Downloading…".to_owned()
                        } else if file.size > 0 {
                            format!("{date} · {}", size_text(file.size))
                        } else {
                            date.clone()
                        };
                        let opened = ui
                            .push_id(&file.id, |ui| match self.look {
                                Look::Grid => {
                                    let content = Card {
                                        name: file.stem(),
                                        detail: &detail,
                                        picture: None,
                                        icon: if is_opening {
                                            Icon::CloudDownload
                                        } else {
                                            Icon::Cloud
                                        },
                                        selected: is_opening,
                                        star: None,
                                    };
                                    let resp = card(ui, theme, width, &content).response;
                                    resp.clicked() || is_opened(&resp)
                                }
                                Look::List => {
                                    let size = if is_opening {
                                        "Opening…".to_owned()
                                    } else {
                                        size_text(file.size)
                                    };
                                    let columns =
                                        [(date.as_str(), DATE_WIDTH), (size.as_str(), SIZE_WIDTH)];
                                    let (resp, _) =
                                        table_row(ui, theme, file.stem(), &columns, is_opening);
                                    let resp = pointing(ui, resp);
                                    resp.clicked() || is_opened(&resp)
                                }
                            })
                            .inner;
                        if opened && !is_opening {
                            action = Some(Action::Ask(Request::OpenDriveFile((*file).clone())));
                        }
                    }
                });
            }
        });
        action
    }

    /// The path to this place, and secondary file utilities.
    fn header(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: Option<&Path>,
        drive: &GoogleDrive,
    ) -> Option<Action> {
        let mut action = None;
        let is_compact = ui.available_width() < COMPACT_HEADER;
        ui.horizontal(|ui| {
            action = self.path(ui, theme, root);
            right_end(ui, |ui| {
                if let Place::Folder(folder) = &self.place
                    && icon_button(ui, theme, Icon::FolderPlus, "Add folder", None, false).clicked()
                {
                    action = Some(Action::NewFolder(folder.clone()));
                }
                if self.place == Place::GoogleDrive {
                    if !drive.is_connected() && !drive.is_connecting() {
                        if large_button(
                            ui,
                            theme,
                            Icon::Cloud,
                            "Connect Google Drive",
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            action = Some(Action::Ask(Request::ConnectGoogleDrive));
                        }
                    } else if drive.is_connected()
                        && large_button(
                            ui,
                            theme,
                            Icon::SlidersHorizontal,
                            "Drive settings",
                            ButtonKind::Secondary,
                        )
                        .clicked()
                    {
                        action = Some(Action::Ask(Request::Settings));
                    }
                    return;
                }
                if self.place == Place::Trash {
                    return;
                }
                let (icon, name) = (Icon::Folder, "Open file…");
                let open = match is_compact {
                    true => icon_button(ui, theme, icon, name, None, false),
                    false => large_button(ui, theme, icon, name, ButtonKind::Secondary),
                };
                if open.clicked() {
                    action = Some(Action::Ask(Request::OpenOther));
                }
            });
        });
        action
    }

    fn empty_state(&mut self, ui: &mut Ui, theme: &Theme) -> Option<Action> {
        let (icon, title, hint, cta) = if !self.search.is_empty() {
            (
                Icon::Files,
                "No matching designs",
                "Try a different search term or clear the filter.",
                Some("Clear search"),
            )
        } else {
            match &self.place {
                Place::Recent => (
                    Icon::Clock,
                    "Nothing opened yet",
                    "Designs you open will show up here for quick access.",
                    None,
                ),
                Place::Starred => (
                    Icon::Star,
                    "No starred designs yet",
                    "Click the star on any design card to pin it here.",
                    None,
                ),
                _ => (
                    Icon::Frame,
                    "Your studio is ready",
                    "Start a fresh design, board, or deck from the strip above.",
                    Some("New design"),
                ),
            }
        };
        centered_empty_card(ui, theme, icon, title, hint, |ui| {
            let cta_label = cta?;
            if !self.search.is_empty() {
                if button(ui, theme, cta_label, ButtonKind::Secondary).clicked() {
                    self.search.clear();
                }
                None
            } else if large_button(ui, theme, Icon::Plus, cta_label, ButtonKind::Primary).clicked()
            {
                Some(Action::Ask(Request::New(DocumentKind::Design)))
            } else {
                None
            }
        })
    }

    /// The folders around this one. A click leads back to them.
    fn path(&self, ui: &mut Ui, theme: &Theme, root: Option<&Path>) -> Option<Action> {
        let title_font = fonts::semibold(fonts::size::SCREEN_TITLE);
        let folder = match (&self.place, root) {
            (Place::Folder(folder), Some(root)) if self.search.is_empty() => (folder, root),
            (place, _) => {
                let text = match place {
                    Place::Trash => "Trash",
                    Place::GoogleDrive => "Google Drive",
                    _ if !self.search.is_empty() => "Search",
                    Place::Recent => "Recent",
                    Place::Starred => "Starred",
                    _ => "All designs",
                };
                ui.label(RichText::new(text).font(title_font));
                return None;
            }
        };
        let (folder, root) = folder;
        let mut action = None;
        // From the inside to the outside, without the library itself.
        let around = folder.ancestors().skip(1).take_while(|path| *path != root);
        let mut around: Vec<_> = around.collect();
        around.reverse();
        let mut link = |ui: &mut Ui, text: String, place| {
            let galley =
                ui.painter()
                    .layout_no_wrap(text.clone(), title_font.clone(), theme.text_muted);
            let size = vec2(galley.size().x + 2.0 * space::XS, galley.size().y + 4.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let hover = hover_t(ui, &response);
            if hover > 0.01 {
                ui.painter().rect_filled(
                    rect,
                    radius::SMALL,
                    theme.surface_panel.gamma_multiply(hover),
                );
            }
            let color = lerp_color(theme.text_muted, theme.text_primary, hover);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                &text,
                title_font.clone(),
                color,
            );
            if pointing(ui, response).clicked() {
                action = Some(Action::Show(place));
            }
            ui.label(
                RichText::new("›")
                    .font(fonts::regular(fonts::size::TITLE))
                    .color(theme.text_muted),
            );
        };
        link(ui, "All designs".to_owned(), Place::All);
        for path in around {
            link(ui, name(path), Place::Folder(path.to_owned()));
        }
        ui.label(RichText::new(name(folder)).font(title_font));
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
            Place::All | Place::Trash | Place::GoogleDrive => true,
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

    /// Dedicated Trash section with summary banner, search/sort, and clear per-item actions.
    fn trash_view(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: &Path,
        listing: Option<&Scanned>,
        drive: &GoogleDrive,
    ) -> Option<Action> {
        let mut action = self.header(ui, theme, Some(root), drive);
        ui.add_space(space::M);
        let Some((listing_result, trashed)) = listing else {
            ui.label(
                RichText::new("Reading trash…")
                    .font(fonts::medium(fonts::size::BODY))
                    .color(theme.text_muted),
            );
            return action;
        };
        if let Err(error) = listing_result {
            let text = format!("The library folder could not be read. {error}");
            ui.label(RichText::new(text).color(theme.status_danger));
            if button(ui, theme, "Choose another folder", ButtonKind::Secondary).clicked() {
                action = Some(Action::Ask(Request::ChooseFolder));
            }
            return action;
        }
        if trashed.is_empty() {
            return action.or(centered_empty_card(
                ui,
                theme,
                Icon::Trash2,
                "Trash is empty",
                "Deleted designs and folders appear here so you can restore them anytime.",
                |_| None,
            ));
        }

        // Summary callout banner with clear explanation and Empty trash action.
        let banner_fill = theme
            .surface_panel
            .blend(theme.status_danger.gamma_multiply(0.06));
        let banner_border = theme
            .border_subtle
            .blend(theme.status_danger.gamma_multiply(0.24));
        Frame::new()
            .fill(banner_fill)
            .stroke(Stroke::new(1.0, banner_border))
            .corner_radius(radius::CARD)
            .inner_margin(Margin::symmetric(space::L as i8, space::M as i8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (badge, _) = ui.allocate_exact_size(
                        vec2(TRASH_BADGE_SIDE, TRASH_BADGE_SIDE),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(
                        badge,
                        radius::CONTROL,
                        theme.status_danger.gamma_multiply(0.14),
                    );
                    ui.painter().text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        char::from(Icon::Trash2),
                        fonts::icon_font(18.0),
                        theme.status_danger,
                    );
                    ui.add_space(space::S);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new(trash_headline(trashed.len()))
                                .font(fonts::semibold(fonts::size::TITLE))
                                .color(theme.text_primary),
                        );
                        ui.label(
                            RichText::new(
                                "Restore items back to their original folder, or delete them permanently.",
                            )
                            .font(fonts::regular(fonts::size::LABEL))
                            .color(theme.text_muted),
                        );
                    });
                    right_end(ui, |ui| {
                        if large_button(
                            ui,
                            theme,
                            Icon::Trash2,
                            "Empty trash",
                            ButtonKind::Danger,
                        )
                        .clicked()
                        {
                            action = Some(Action::EmptyTrash);
                        }
                    });
                });
            });

        ui.add_space(space::L);

        let query = self.search.trim().to_ascii_lowercase();
        let mut filtered: Vec<&Trashed> = trashed
            .iter()
            .filter(|item| {
                if query.is_empty() {
                    return true;
                }
                let item_name = name(&item.path).to_ascii_lowercase();
                let origin = item.original.to_string_lossy().to_ascii_lowercase();
                item_name.contains(&query) || origin.contains(&query)
            })
            .collect();
        match self.order {
            Order::Newest => filtered.sort_by_key(|item| Reverse(item.deleted)),
            Order::Name => filtered.sort_by_key(|item| name(&item.path).to_ascii_lowercase()),
        }

        // Toolbar row: breakdown / filter status on left, refresh & sort on right.
        let breakdown = if query.is_empty() {
            trash_breakdown(trashed)
        } else {
            format!(
                "Showing {} of {} matching \"{}\"",
                filtered.len(),
                trashed.len(),
                self.search.trim()
            )
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(breakdown)
                    .font(fonts::medium(fonts::size::BODY))
                    .color(theme.text_muted),
            );
            if !query.is_empty() && button(ui, theme, "Clear", ButtonKind::Quiet).clicked() {
                self.search.clear();
            }
            right_end(ui, |ui| {
                if icon_button(
                    ui,
                    theme,
                    Icon::RefreshCw,
                    "Refresh trash",
                    Some("F5"),
                    false,
                )
                .clicked()
                {
                    self.refresh();
                }
                let mut order = Some(self.order);
                let orders = [(Order::Newest, "Recently deleted"), (Order::Name, "Name")];
                ui.allocate_ui(vec2(148.0, height::CONTROL), |ui| {
                    if dropdown(ui, theme, "Sort trash", &mut order, &orders) {
                        self.order = order.unwrap_or(self.order);
                    }
                });
            });
        });

        ui.add_space(space::S);

        if filtered.is_empty() {
            return action.or(centered_empty_card(
                ui,
                theme,
                Icon::Search,
                "No matching items in Trash",
                "Try a different search term or clear the filter.",
                |ui| {
                    if button(ui, theme, "Clear search", ButtonKind::Secondary).clicked() {
                        self.search.clear();
                    }
                    None
                },
            ));
        }

        let now = SystemTime::now();
        let area = ScrollArea::vertical().auto_shrink(false);
        ui.spacing_mut().item_spacing.y = space::S;
        area.show_rows(ui, TRASH_ROW_HEIGHT, filtered.len(), |ui, rows| {
            for item in &filtered[rows] {
                let row_action = ui
                    .push_id(&item.path, |ui| trash_item_row(ui, theme, item, now))
                    .inner;
                action = action.take().or(row_action);
            }
        });
        action
    }

    /// The line above the files. Returns whether the refresh button was clicked.
    fn looks(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        text: &str,
        has_files: bool,
        is_drive: bool,
    ) -> bool {
        let mut refreshed = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(text)
                    .font(fonts::medium(fonts::size::BODY))
                    .color(theme.text_muted),
            );
            right_end(ui, |ui| {
                let name = if is_drive {
                    "Refresh Google Drive folder"
                } else {
                    "Read the folders again"
                };
                if icon_button(ui, theme, Icon::RefreshCw, name, Some("F5"), false).clicked() {
                    refreshed = true;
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
        refreshed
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
        if self.look == Look::List {
            list_header(ui, theme);
        }
        let (row_height, gap) = match self.look {
            Look::Grid => (card_height(width), CARD_GAPS.y),
            Look::List => (LIST_ROW_HEIGHT, space::XXS),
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
                    response: pointing(ui, response),
                    star_clicked: false,
                    name,
                }
            }
        }
    }
}

fn drive_connect_card(ui: &mut Ui, theme: &Theme, drive: &GoogleDrive) -> Option<Action> {
    let hint = format!(
        "Designs are stored strictly inside your \"{}\" folder in Google Drive — other .dnk files in Drive are never read.",
        drive.config.folder_name
    );
    centered_empty_card(
        ui,
        theme,
        Icon::Cloud,
        "Connect Google Drive",
        &hint,
        |ui| {
            if drive.is_connecting() {
                ui.label(
                    RichText::new("Complete sign-in in your browser…").color(theme.text_primary),
                );
                ui.add_space(space::S);
                if button(ui, theme, "Cancel sign-in", ButtonKind::Secondary).clicked() {
                    return Some(Action::Ask(Request::CancelGoogleDriveSignIn));
                }
                None
            } else if large_button(
                ui,
                theme,
                Icon::Cloud,
                "Connect Google Drive",
                ButtonKind::Primary,
            )
            .clicked()
            {
                Some(Action::Ask(Request::ConnectGoogleDrive))
            } else {
                None
            }
        },
    )
}

fn centered_empty_card(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    title: &str,
    hint: &str,
    action_ui: impl FnOnce(&mut Ui) -> Option<Action>,
) -> Option<Action> {
    let mut action = None;
    let available = ui.available_size();
    ui.allocate_ui_with_layout(
        vec2(available.x, available.y.max(240.0)),
        eframe::egui::Layout::centered_and_justified(eframe::egui::Direction::TopDown),
        |ui| {
            Frame::new()
                .fill(theme.surface_panel)
                .stroke(Stroke::new(1.0, theme.border_subtle))
                .corner_radius(radius::CARD)
                .inner_margin(Margin::symmetric(28, 28))
                .show(ui, |ui| {
                    ui.set_max_width(380.0);
                    ui.vertical_centered(|ui| {
                        let (medallion, _) =
                            ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                        ui.painter().circle_filled(
                            medallion.center(),
                            24.0,
                            theme.surface_app.blend(theme.accent.gamma_multiply(0.14)),
                        );
                        ui.painter().circle_stroke(
                            medallion.center(),
                            24.0,
                            Stroke::new(1.0, theme.accent_line.gamma_multiply(0.35)),
                        );
                        ui.painter().text(
                            medallion.center(),
                            Align2::CENTER_CENTER,
                            char::from(icon),
                            fonts::icon_font(22.0),
                            theme.accent_line,
                        );
                        ui.add_space(space::M);
                        ui.label(
                            RichText::new(title)
                                .font(fonts::semibold(fonts::size::TITLE))
                                .color(theme.text_primary),
                        );
                        ui.add_space(space::XS);
                        ui.label(
                            RichText::new(hint)
                                .font(fonts::regular(fonts::size::BODY))
                                .color(theme.text_muted)
                                .line_height(Some(19.0)),
                        );
                        ui.add_space(space::M);
                        action = action_ui(ui);
                    });
                });
        },
    );
    action
}

fn list_header(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let mut area = rect.shrink2(vec2(space::S, 0.0));
    let font = fonts::semibold(fonts::size::LABEL);
    for (label, width) in [("MODIFIED", DATE_WIDTH), ("SIZE", SIZE_WIDTH)]
        .iter()
        .rev()
    {
        let left = area.right() - width;
        draw_with_font(
            ui,
            area.with_min_x(left),
            label,
            font.clone(),
            theme.text_muted,
        );
        area.max.x = left - space::S;
    }
    draw_with_font(ui, area, "NAME", font, theme.text_muted);
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme.border_subtle),
    );
    ui.add_space(space::XS);
}

fn create_strip(ui: &mut Ui, theme: &Theme, in_drive: bool) -> Option<Action> {
    let available = ui.available_width();
    let compact = available < WIDE_HEADER;
    let gap = space::M;
    let tile_width = ((available - 2.0 * gap) / 3.0).max(80.0);
    let tile_height = if compact {
        COMPACT_TILE_HEIGHT
    } else {
        TILE_HEIGHT
    };
    let tiles = [
        (
            DocumentKind::Design,
            Icon::Frame,
            "New design",
            "Screens & interfaces",
            theme.accent,
            theme.text_on_accent,
            true,
        ),
        (
            DocumentKind::Board,
            Icon::Workflow,
            "New board",
            "Flows & sticky notes",
            theme.canvas_selection,
            theme.canvas_selection,
            false,
        ),
        (
            DocumentKind::Deck,
            Icon::Presentation,
            "New deck",
            "Slides & presentations",
            theme.canvas_component,
            theme.canvas_component,
            false,
        ),
    ];
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (kind, icon, title, subtitle, accent, icon_fg, is_hero) in tiles {
            let response = create_tile(
                ui,
                theme,
                vec2(tile_width, tile_height),
                icon,
                title,
                (!compact).then_some(subtitle),
                accent,
                icon_fg,
                is_hero,
            );
            if response.clicked() {
                chosen = Some(Action::Ask(if in_drive {
                    Request::NewInDrive(kind)
                } else {
                    Request::New(kind)
                }));
            }
        }
    });
    chosen
}

#[allow(clippy::too_many_arguments)]
fn create_tile(
    ui: &mut Ui,
    theme: &Theme,
    size: Vec2,
    icon: Icon,
    title: &str,
    subtitle: Option<&str>,
    accent: Color32,
    icon_fg: Color32,
    is_hero: bool,
) -> Response {
    ui.push_id(title, |ui| {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));

        let hover = hover_t(ui, &response);
        let press = press_t(ui, &response);
        let lift = -1.5 * hover + 1.0 * press;
        let visual = rect.translate(vec2(0.0, lift));

        // Keep Dark-mode hero tint gentle so subtitle text stays comfortably >= 5:1 WCAG AA.
        let rest_tint = if is_hero { 0.06 } else { 0.0 };
        let hover_tint = if is_hero { 0.11 } else { 0.08 };
        let press_tint = if is_hero { 0.15 } else { 0.12 };
        let rest_fill = theme.surface_panel.blend(accent.gamma_multiply(rest_tint));
        let hover_fill = theme.surface_panel.blend(accent.gamma_multiply(hover_tint));
        let press_fill = theme.surface_panel.blend(accent.gamma_multiply(press_tint));
        let fill = lerp_color(lerp_color(rest_fill, hover_fill, hover), press_fill, press);

        let rest_border = if is_hero {
            accent.gamma_multiply(0.45)
        } else {
            lerp_color(theme.border_subtle, theme.border_strong, 0.25)
        };
        let hover_border = accent.gamma_multiply(if is_hero { 0.90 } else { 0.78 });
        let outline = lerp_color(rest_border, hover_border, hover.max(press));

        let shadow_color = if is_hero {
            accent.gamma_multiply((0.12 + 0.18 * hover - 0.12 * press).max(0.0))
        } else {
            theme
                .shadow_float
                .gamma_multiply((0.18 + 0.36 * hover - 0.24 * press).max(0.0))
        };
        drop_shadow(ui, visual, radius::CARD, 4, 12, shadow_color);
        ui.painter().rect(
            visual,
            radius::CARD,
            fill,
            Stroke::new(1.0, outline),
            StrokeKind::Inside,
        );
        let sheen = if is_hero {
            0.16 + 0.12 * hover
        } else if theme.is_dark {
            0.06 + 0.06 * hover
        } else {
            0.55
        };
        top_sheen(ui, visual, radius::CARD, sheen * (1.0 - 0.5 * press));
        focus_ring(ui, theme, rect, &response);

        let badge_side = if subtitle.is_some() {
            TILE_BADGE
        } else {
            COMPACT_TILE_BADGE
        };
        let badge = Rect::from_min_size(
            pos2(
                visual.left() + space::M,
                visual.center().y - badge_side / 2.0,
            ),
            vec2(badge_side, badge_side),
        );
        let badge_fill = if is_hero {
            lerp_color(theme.accent, theme.accent_hover, hover)
        } else {
            accent.gamma_multiply(0.16 + 0.10 * hover)
        };
        ui.painter().rect_filled(badge, radius::MENU, badge_fill);
        if is_hero {
            top_sheen(ui, badge, radius::MENU, 0.30);
        }
        ui.painter().text(
            badge.center(),
            Align2::CENTER_CENTER,
            char::from(icon),
            fonts::icon_font(fonts::size::ICON),
            icon_fg,
        );

        let arrow_space = if subtitle.is_some() { 28.0 } else { 12.0 };
        let text_left = badge.right() + space::M;
        let text_right = (visual.right() - arrow_space).max(text_left);

        if let Some(sub) = subtitle {
            let title_rect = Rect::from_min_max(
                pos2(text_left, visual.center().y - 20.0),
                pos2(text_right, visual.center().y - 1.0),
            );
            let sub_rect = Rect::from_min_max(
                pos2(text_left, visual.center().y + 1.0),
                pos2(text_right, visual.center().y + 19.0),
            );
            draw_with_font(
                ui,
                title_rect,
                title,
                fonts::semibold(fonts::size::TITLE),
                theme.text_primary,
            );
            let sub_color = lerp_color(
                theme.text_muted,
                theme.text_primary,
                0.30 * hover.max(press),
            );
            draw_with_font(
                ui,
                sub_rect,
                sub,
                fonts::regular(fonts::size::LABEL),
                sub_color,
            );
            let cue_color = lerp_color(
                theme.text_muted,
                if is_hero { theme.accent_line } else { accent },
                hover,
            );
            ui.painter().text(
                pos2(
                    visual.right() - space::M - 4.0 + 2.5 * hover,
                    visual.center().y,
                ),
                Align2::CENTER_CENTER,
                char::from(Icon::ArrowRight),
                fonts::icon_font(15.0),
                cue_color,
            );
        } else {
            let title_rect = Rect::from_min_max(
                pos2(text_left, visual.top()),
                pos2(text_right, visual.bottom()),
            );
            draw_with_font(
                ui,
                title_rect,
                title,
                fonts::semibold(fonts::size::BODY),
                theme.text_primary,
            );
        }

        pointing(ui, response)
    })
    .inner
}

fn trash_headline(count: usize) -> String {
    match count {
        1 => "1 item in Trash".to_owned(),
        n => format!("{n} items in Trash"),
    }
}

fn trash_breakdown(trashed: &[Trashed]) -> String {
    let folders = trashed.iter().filter(|item| item.is_folder).count();
    let designs = trashed.len() - folders;
    let parts = [(folders, "folder"), (designs, "design")];
    parts
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, label)| match count {
            1 => format!("1 {label}"),
            n => format!("{n} {label}s"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn trash_origin_label(original: &Path) -> String {
    match original.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            format!("From {}", parent.to_string_lossy())
        }
        _ => "From All designs".to_owned(),
    }
}

fn trash_item_row(ui: &mut Ui, theme: &Theme, item: &Trashed, now: SystemTime) -> Option<Action> {
    const ACTIONS_WIDTH: f32 = 160.0;
    let item_name = name(&item.path);
    let size = vec2(ui.available_width(), TRASH_ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let hovered = response.hovered() || ui.rect_contains_pointer(rect);
    let hover = ui
        .ctx()
        .animate_bool_responsive(response.id.with("trash_row_hover"), hovered);

    let fill = lerp_color(theme.surface_panel, theme.surface_field, 0.45 * hover);
    let outline = lerp_color(theme.border_subtle, theme.border_strong, 0.65 * hover);
    ui.painter().rect(
        rect,
        radius::CARD,
        fill,
        Stroke::new(1.0, outline),
        StrokeKind::Inside,
    );
    if hover > 0.01 {
        let sheen = if theme.is_dark { 0.06 } else { 0.45 };
        top_sheen(ui, rect, radius::CARD, sheen * hover);
    }

    // Left type badge (Folder vs Design).
    let badge = Rect::from_min_size(
        pos2(
            rect.left() + space::M,
            rect.center().y - TRASH_BADGE_SIDE / 2.0,
        ),
        vec2(TRASH_BADGE_SIDE, TRASH_BADGE_SIDE),
    );
    let (badge_fill, icon, icon_color) = if item.is_folder {
        (
            theme.accent.gamma_multiply(0.14 + 0.08 * hover),
            Icon::Folder,
            theme.accent_line,
        )
    } else {
        (
            lerp_color(theme.surface_field, theme.surface_selected, 0.35 * hover),
            Icon::File,
            lerp_color(theme.text_muted, theme.text_primary, 0.40 + 0.60 * hover),
        )
    };
    ui.painter().rect_filled(badge, radius::CONTROL, badge_fill);
    ui.painter().text(
        badge.center(),
        Align2::CENTER_CENTER,
        char::from(icon),
        fonts::icon_font(18.0),
        icon_color,
    );

    // Middle two-line metadata, truncated cleanly before the action buttons.
    let text_left = badge.right() + space::M;
    let text_right = (rect.right() - space::M - ACTIONS_WIDTH - space::M).max(text_left);
    let title_rect = Rect::from_min_max(
        pos2(text_left, rect.center().y - 19.0),
        pos2(text_right, rect.center().y - 1.0),
    );
    let meta_rect = Rect::from_min_max(
        pos2(text_left, rect.center().y + 1.0),
        pos2(text_right, rect.center().y + 19.0),
    );
    draw_with_font(
        ui,
        title_rect,
        &item_name,
        fonts::semibold(fonts::size::BODY),
        theme.text_primary,
    );
    let origin = trash_origin_label(&item.original);
    let deleted = ago(item.deleted, now);
    let meta = if item.is_folder {
        format!("Folder · {origin} · Deleted {deleted}")
    } else {
        format!("{origin} · Deleted {deleted}")
    };
    draw_with_font(
        ui,
        meta_rect,
        &meta,
        fonts::regular(fonts::size::LABEL),
        theme.text_muted,
    );

    // Right-aligned tactile actions: Restore + Delete permanently.
    let actions_rect = Rect::from_min_max(
        pos2(
            (rect.right() - space::M - ACTIONS_WIDTH).max(text_left),
            rect.top(),
        ),
        pos2(rect.right() - space::M, rect.bottom()),
    );
    let mut action = None;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(actions_rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            if trash_delete_button(ui, theme).clicked() {
                action = Some(Action::ConfirmDeleteOne(item.clone()));
            }
            if large_button(ui, theme, Icon::RotateCcw, "Restore", ButtonKind::Secondary)
                .on_hover_text("Restore to original folder")
                .clicked()
            {
                action = Some(Action::Restore(item.clone()));
            }
        },
    );
    action
}

fn trash_delete_button(ui: &mut Ui, theme: &Theme) -> Response {
    let side = height::LARGE_BUTTON;
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Delete permanently"));
    let hover = hover_t(ui, &response);
    let press = press_t(ui, &response);
    let visual = rect.translate(vec2(0.0, press));
    let fill = lerp_color(
        Color32::TRANSPARENT,
        theme.status_danger.gamma_multiply(0.14 + 0.08 * press),
        hover.max(press),
    );
    let outline = lerp_color(
        theme.border_subtle,
        theme.status_danger.gamma_multiply(0.60),
        hover.max(press),
    );
    ui.painter().rect(
        visual,
        radius::CONTROL,
        fill,
        Stroke::new(1.0, outline),
        StrokeKind::Inside,
    );
    focus_ring(ui, theme, rect, &response);
    let icon_color = lerp_color(theme.text_muted, theme.status_danger, hover.max(press));
    ui.painter().text(
        visual.center(),
        Align2::CENTER_CENTER,
        char::from(Icon::Trash2),
        fonts::icon_font(fonts::size::ICON),
        icon_color,
    );
    pointing(ui, response).on_hover_text("Delete permanently")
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

    #[test]
    fn trash_labels_are_readable_for_root_and_nested_items() {
        assert_eq!(trash_headline(1), "1 item in Trash");
        assert_eq!(trash_headline(4), "4 items in Trash");
        assert_eq!(
            trash_origin_label(Path::new("Landing.dnk")),
            "From All designs"
        );
        assert_eq!(
            trash_origin_label(Path::new("Clients/Acme/Landing.dnk")),
            "From Clients/Acme"
        );
        let now = SystemTime::now();
        let items = vec![
            Trashed {
                path: ".trash/1/Landing.dnk".into(),
                original: "Landing.dnk".into(),
                deleted: now,
                is_folder: false,
            },
            Trashed {
                path: ".trash/2/Archive".into(),
                original: "Clients/Archive".into(),
                deleted: now,
                is_folder: true,
            },
        ];
        assert_eq!(trash_breakdown(&items), "1 folder, 1 design");
    }
}
