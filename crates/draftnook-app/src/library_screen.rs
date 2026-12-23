//! The start screen with all designs (S-1).

mod files;
mod sidebar;

use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use draftnook_library::{Listing, create_folder, duplicate, move_into, name, rename, scan};
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{ButtonKind, MenuItem, Theme, button, context_menu, fonts, rename_field};
use eframe::egui::{
    self, Align2, CentralPanel, Context, CursorIcon, Event, Frame, Id, Key, LayerId, Margin, Panel,
    Rect, Response, RichText, Stroke, StrokeKind, Ui, vec2,
};

use crate::thumbnails::Thumbnails;
use files::{Look, Order};

const SIDEBAR_WIDTH: f32 = 220.0;

/// What the screen cannot do itself.
pub enum Request {
    Open(PathBuf),
    New,
    /// Asks for a file that can be anywhere.
    OpenOther,
    /// Asks for another folder.
    ChooseFolder,
    UseFolder(PathBuf),
    /// Something went wrong.
    Tell(String),
}

/// What the right side shows.
#[derive(Debug, Clone, PartialEq)]
enum Place {
    All,
    Folder(PathBuf),
}

/// What was clicked. It happens after drawing, because it can change what is drawn.
enum Action {
    Show(Place),
    /// Creates a folder inside of this one.
    NewFolder(PathBuf),
    StartRenaming(PathBuf),
    Rename(PathBuf, String),
    Duplicate(PathBuf),
    /// Shows it in Explorer.
    Reveal(PathBuf),
    /// Moves the first one into the second one.
    Move(PathBuf, PathBuf),
    Ask(Request),
}

#[derive(Clone, Copy)]
enum Choice {
    Open,
    Rename,
    Duplicate,
    Reveal,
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
    place: Place,
    selected: Option<PathBuf>,
    /// With the name that was typed so far.
    renaming: Option<(PathBuf, String)>,
    dragged: Option<PathBuf>,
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
            place: Place::All,
            selected: None,
            renaming: None,
            dragged: None,
            look: Look::Grid,
            order: Order::Newest,
            thumbnails: Thumbnails::new(ctx),
        }
    }

    /// Where new designs go.
    pub fn folder(&self) -> Option<&Path> {
        match &self.place {
            Place::Folder(folder) => Some(folder),
            Place::All => self.root.as_deref(),
        }
    }

    /// Reads the folders again.
    pub fn refresh(&mut self) {
        self.is_outdated = true;
    }

    fn scan(&mut self, ctx: &Context) {
        if let Some(scanning) = &self.scanning
            && let Ok(listing) = scanning.try_recv()
        {
            // The folder may have been deleted in Explorer.
            if let (Place::Folder(folder), Ok(listing)) = (&self.place, &listing)
                && !listing.folders.contains(folder)
            {
                self.place = Place::All;
            }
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
        let frame = Frame::new().fill(theme.surface_panel);
        let Some(root) = self.root.clone() else {
            let frame = frame.inner_margin(Margin::same(space::XL as i8));
            let panel = CentralPanel::no_frame().frame(frame);
            return panel.show(ui, |ui| welcome(ui, theme)).inner;
        };
        // Taken out, so the parts below can change the rest of the screen.
        let listing = self.listing.take();
        let folders = match &listing {
            Some(Ok(listing)) => &listing.folders[..],
            _ => &[],
        };
        let sidebar = Panel::left("library places")
            .exact_size(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(frame.inner_margin(Margin::same(space::S as i8)))
            .show(ui, |ui| self.sidebar(ui, theme, &root, folders));
        let files = CentralPanel::no_frame()
            .frame(frame.inner_margin(Margin::same(space::XL as i8)))
            .show(ui, |ui| self.files(ui, theme, &root, listing.as_ref()));
        self.listing = listing;
        self.drag(ui);
        sidebar
            .inner
            .or(files.inner)
            .and_then(|action| self.act(action))
    }

    fn act(&mut self, action: Action) -> Option<Request> {
        let result = match action {
            Action::Ask(request) => return Some(request),
            Action::Show(place) => {
                self.place = place;
                self.selected = None;
                return None;
            }
            Action::Reveal(path) => {
                // Without quotes around the path alone, Explorer would misread spaces.
                let argument = format!("/select,\"{}\"", path.display());
                let started = Command::new("explorer").raw_arg(argument).spawn();
                return started.err().map(|error| Request::Tell(error.to_string()));
            }
            Action::StartRenaming(path) => {
                let old = name(&path);
                self.renaming = Some((path, old));
                return None;
            }
            Action::NewFolder(parent) => create_folder(&parent, "New folder").inspect(|path| {
                self.renaming = Some((path.clone(), name(path)));
            }),
            Action::Rename(path, name) => {
                rename(&path, &name).inspect(|new| self.follow(&path, new))
            }
            Action::Duplicate(path) => duplicate(&path).inspect(|new| {
                self.selected = Some(new.clone());
            }),
            Action::Move(path, folder) => {
                move_into(&path, &folder).inspect(|new| self.follow(&path, new))
            }
        };
        self.is_outdated = true;
        result.err().map(|error| Request::Tell(error.to_string()))
    }

    /// The name follows the pointer until it is released.
    fn drag(&mut self, ui: &Ui) {
        let Some(path) = &self.dragged else {
            return;
        };
        let (pointer, is_down, is_cancelled) = ui.input(|input| {
            let pointer = &input.pointer;
            let is_cancelled = input.key_pressed(Key::Escape);
            (pointer.latest_pos(), pointer.primary_down(), is_cancelled)
        });
        if let Some(pointer) = pointer {
            let layer = LayerId::new(egui::Order::Tooltip, Id::unique("dragged design"));
            let painter = ui.ctx().layer_painter(layer);
            let at = pointer + vec2(space::L, 0.0);
            let font = fonts::regular(fonts::size::BODY);
            let color = ui.visuals().text_color();
            painter.text(at, Align2::LEFT_CENTER, name(path), font, color);
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        // The folder below the pointer has seen the release already.
        if is_cancelled || !is_down {
            self.dragged = None;
        }
    }

    /// Marks a folder below the pointer. When the pointer is released there, the dragged
    /// design moves into it.
    fn drop_target(&self, ui: &Ui, theme: &Theme, area: Rect, folder: &Path) -> Option<Action> {
        let dragged = self
            .dragged
            .as_deref()
            .filter(|dragged| *dragged != folder)?;
        if !ui.rect_contains_pointer(area) {
            return None;
        }
        let outline = Stroke::new(2.0, theme.accent);
        ui.painter()
            .rect_stroke(area, radius::CONTROL, outline, StrokeKind::Inside);
        let is_released = ui.input(|input| input.pointer.primary_released());
        is_released.then(|| Action::Move(dragged.to_owned(), folder.to_owned()))
    }

    /// The menu for a design or a folder.
    fn menu(
        &self,
        ui: &Ui,
        theme: &Theme,
        response: &Response,
        path: &Path,
        is_file: bool,
    ) -> Option<Action> {
        let item = |action, label, shortcut| MenuItem {
            action,
            label,
            shortcut,
            enabled: true,
        };
        let mut items = vec![
            item(Choice::Open, "Open", ""),
            item(Choice::Rename, "Rename", "F2"),
        ];
        if is_file {
            items.push(item(Choice::Duplicate, "Duplicate", ""));
        }
        items.push(item(Choice::Reveal, "Show in Explorer", ""));
        let is_clicked = response.secondary_clicked();
        let path = path.to_owned();
        Some(
            match context_menu(ui, theme, response, is_clicked, &[items])? {
                Choice::Open if is_file => Action::Ask(Request::Open(path)),
                Choice::Open => Action::Show(Place::Folder(path)),
                Choice::Rename => Action::StartRenaming(path),
                Choice::Duplicate => Action::Duplicate(path),
                Choice::Reveal => Action::Reveal(path),
            },
        )
    }

    fn is_renaming(&self, path: &Path) -> bool {
        let renaming = self.renaming.as_ref();
        renaming.is_some_and(|(renaming, _)| renaming == path)
    }

    fn rename_field(&mut self, ui: &mut Ui, theme: &Theme, area: Rect) -> Option<Action> {
        let (_, new) = self.renaming.as_mut()?;
        if !rename_field(ui, theme, "Name", new, area) {
            return None;
        }
        let (path, new) = self.renaming.take()?;
        (new != name(&path)).then_some(Action::Rename(path, new))
    }

    /// Stays in a folder that has moved.
    fn follow(&mut self, old: &Path, new: &Path) {
        if self.selected.as_deref() == Some(old) {
            self.selected = Some(new.to_owned());
        }
        if let Place::Folder(folder) = &mut self.place
            && let Ok(inner) = folder.strip_prefix(old)
        {
            *folder = match inner.as_os_str().is_empty() {
                true => new.to_owned(),
                false => new.join(inner),
            };
        }
    }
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
