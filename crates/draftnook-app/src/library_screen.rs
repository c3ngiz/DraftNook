//! The start screen with all designs (S-1).

use std::cmp::Reverse;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::SystemTime;

use draftnook_library::{Entry, Listing, scan};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ButtonKind, Card, Icon, Theme, button, card, card_height, dropdown, fonts, icon_button,
    segmented_control, table_row,
};
use eframe::egui::{
    Align, CentralPanel, Context, Event, Frame, Key, Layout, Margin, Response, RichText,
    ScrollArea, Ui, vec2,
};

use crate::ago::ago;
use crate::thumbnails::Thumbnails;

/// The columns on the right of a row.
const DATE_WIDTH: f32 = 160.0;
const SIZE_WIDTH: f32 = 80.0;
/// Cards are at least this wide.
const CARD_WIDTH: f32 = 200.0;
const ORDER_WIDTH: f32 = 140.0;

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Grid,
    List,
}

#[derive(Clone, Copy, PartialEq)]
enum Order {
    Newest,
    Name,
}

/// What the screen cannot do itself.
pub enum Request {
    Open(PathBuf),
    New,
    /// Asks for a file that can be anywhere.
    OpenOther,
    /// Asks for another folder.
    ChooseFolder,
    UseFolder(PathBuf),
}

pub struct LibraryScreen {
    /// Unknown before the first start is finished.
    root: Option<PathBuf>,
    /// `None` while the folder is read for the first time.
    listing: Option<io::Result<Listing>>,
    /// Large folders and network drives are slow, so another thread reads them.
    scanning: Option<Receiver<io::Result<Listing>>>,
    /// A change during a scan could be missed. So another one follows.
    is_outdated: bool,
    selected: Option<PathBuf>,
    look: Look,
    order: Order,
    thumbnails: Thumbnails,
}

impl LibraryScreen {
    pub fn new(ctx: &Context, root: Option<PathBuf>) -> Self {
        Self {
            root,
            listing: None,
            scanning: None,
            is_outdated: true,
            selected: None,
            look: Look::Grid,
            order: Order::Newest,
            thumbnails: Thumbnails::new(ctx),
        }
    }

    /// Where new designs go.
    pub fn folder(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Reads the folders again.
    pub fn refresh(&mut self) {
        self.is_outdated = true;
    }

    fn scan(&mut self, ctx: &Context) {
        if let Some(scanning) = &self.scanning
            && let Ok(listing) = scanning.try_recv()
        {
            self.listing = Some(listing);
            self.scanning = None;
        }
        // Something may have changed in Explorer.
        let is_back = |event: &Event| matches!(event, Event::WindowFocused(true));
        self.is_outdated |=
            ctx.input(|input| input.key_pressed(Key::F5) || input.events.iter().any(is_back));
        if let Some(root) = &self.root
            && self.scanning.is_none()
            && self.is_outdated
        {
            self.is_outdated = false;
            let (send, receive) = channel();
            let (root, ctx) = (root.clone(), ctx.clone());
            thread::spawn(move || {
                // Fails when the app closed in the meantime.
                let _ = send.send(scan(&root));
                ctx.request_repaint();
            });
            self.scanning = Some(receive);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, theme: &Theme) -> Option<Request> {
        self.scan(ui.ctx());
        let frame = Frame::new()
            .fill(theme.surface_panel)
            .inner_margin(Margin::same(space::XL as i8));
        let panel = CentralPanel::no_frame().frame(frame);
        let shown = panel.show(ui, |ui| match &self.root {
            None => welcome(ui, theme),
            Some(_) => self.files(ui, theme),
        });
        shown.inner
    }

    fn files(&mut self, ui: &mut Ui, theme: &Theme) -> Option<Request> {
        let mut request = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("All designs").font(fonts::semibold(fonts::size::DIALOG_TITLE)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, theme, "New design", ButtonKind::Primary).clicked() {
                    request = Some(Request::New);
                }
                if button(ui, theme, "Open other file…", ButtonKind::Secondary).clicked() {
                    request = Some(Request::OpenOther);
                }
                let name = "Read the folders again";
                if icon_button(ui, theme, Icon::RefreshCw, name, Some("F5"), false).clicked() {
                    self.is_outdated = true;
                }
            });
        });
        ui.add_space(space::M);
        let listing = match &self.listing {
            None => {
                ui.weak("Reading the folder…");
                return request;
            }
            Some(Err(error)) => {
                let text = format!("The library folder could not be read. {error}");
                ui.label(RichText::new(text).color(theme.status_danger));
                if button(ui, theme, "Choose another folder", ButtonKind::Secondary).clicked() {
                    request = Some(Request::ChooseFolder);
                }
                return request;
            }
            Some(Ok(listing)) => listing,
        };
        for problem in &listing.problems {
            ui.label(RichText::new(problem).color(theme.status_danger));
        }
        if listing.files.is_empty() {
            ui.label("No designs yet");
            ui.weak("“New design” creates the first one.");
            return request;
        }
        let mut entries: Vec<_> = listing.files.iter().collect();
        match self.order {
            Order::Newest => entries.sort_by_key(|entry| Reverse(entry.modified)),
            Order::Name => entries.sort_by_key(|entry| entry.name().to_lowercase()),
        }
        ui.horizontal(|ui| {
            let mut look = Some(self.look);
            let looks = [(Look::Grid, "Grid"), (Look::List, "List")];
            if segmented_control(ui, theme, &mut look, &looks) {
                self.look = look.unwrap_or(self.look);
            }
            let mut order = Some(self.order);
            let orders = [(Order::Newest, "Newest first"), (Order::Name, "Name")];
            ui.allocate_ui(vec2(ORDER_WIDTH, height::CONTROL), |ui| {
                if dropdown(ui, theme, "Order", &mut order, &orders) {
                    self.order = order.unwrap_or(self.order);
                }
            });
        });
        ui.add_space(space::S);
        let columns = match self.look {
            Look::Grid => (ui.available_width() / (CARD_WIDTH + space::L)).max(1.0) as usize,
            Look::List => 1,
        };
        let gaps = (columns - 1) as f32 * space::L;
        let width = (ui.available_width() - gaps) / columns as f32;
        let (row_height, gap) = match self.look {
            Look::Grid => (card_height(width), space::L),
            Look::List => (height::CONTROL, 0.0),
        };
        let now = SystemTime::now();
        ui.spacing_mut().item_spacing = vec2(space::L, gap);
        let area = ScrollArea::vertical().auto_shrink(false);
        let rows = entries.len().div_ceil(columns);
        area.show_rows(ui, row_height, rows, |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    for entry in entries.iter().skip(row * columns).take(columns) {
                        let selected = self.selected.as_ref() == Some(&entry.path);
                        let response = ui.push_id(&entry.path, |ui| match self.look {
                            Look::Grid => {
                                let picture = self.thumbnails.get(ui.ctx(), entry);
                                let content = Card {
                                    name: &entry.name(),
                                    detail: &ago(entry.modified, now),
                                    picture,
                                    icon: Icon::File,
                                    selected,
                                };
                                card(ui, theme, width, &content)
                            }
                            Look::List => list_row(ui, theme, entry, selected, now),
                        });
                        let response = response.inner;
                        if response.clicked() || response.gained_focus() {
                            self.selected = Some(entry.path.clone());
                        }
                        if is_opened(&response) {
                            request = Some(Request::Open(entry.path.clone()));
                        }
                    }
                });
            }
        });
        request
    }
}

/// A double click, or Enter with the keyboard focus.
fn is_opened(response: &Response) -> bool {
    let is_mouse = response.ctx.input(|input| input.pointer.any_click());
    response.double_clicked() || (response.clicked() && !is_mouse)
}

/// The first start asks for a folder.
fn welcome(ui: &mut Ui, theme: &Theme) -> Option<Request> {
    ui.label(
        RichText::new("Welcome to DraftNook").font(fonts::semibold(fonts::size::DIALOG_TITLE)),
    );
    ui.add_space(space::S);
    ui.label("Your designs are normal files in a normal folder. Which one should it be?");
    ui.add_space(space::L);
    let suggested = crate::settings::suggested_library();
    let mut request = None;
    if let Some(path) = &suggested {
        ui.label(RichText::new(path.display().to_string()).color(theme.text_muted));
        ui.add_space(space::S);
    }
    ui.horizontal(|ui| {
        if let Some(path) = suggested
            && button(ui, theme, "Use this folder", ButtonKind::Primary).clicked()
        {
            request = Some(Request::UseFolder(path));
        }
        if button(ui, theme, "Choose another folder…", ButtonKind::Secondary).clicked() {
            request = Some(Request::ChooseFolder);
        }
    });
    request
}

fn list_row(
    ui: &mut Ui,
    theme: &Theme,
    entry: &Entry,
    selected: bool,
    now: SystemTime,
) -> Response {
    let columns = [
        (ago(entry.modified, now), DATE_WIDTH),
        (size_text(entry.size), SIZE_WIDTH),
    ];
    let columns = columns
        .each_ref()
        .map(|(text, width)| (text.as_str(), *width));
    table_row(ui, theme, &entry.name(), &columns, selected)
}

fn size_text(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} KB", bytes.div_ceil(1000)),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}
