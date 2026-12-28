//! The start screen with all designs (S-1).

mod files;
mod sidebar;

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use draftnook_doc::DocumentKind;
use draftnook_file::FileError;
use draftnook_library::{
    Index, Listing, Trashed, create_folder, delete_forever, discard, duplicate, move_into, name,
    rename, restore, scan, trash,
};
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{
    ButtonKind, MenuItem, Theme, button, context_menu, dialog, fonts, rename_field,
};
use eframe::egui::{
    self, Align2, CentralPanel, Context, CursorIcon, Event, Frame, Id, Key, LayerId, Margin, Panel,
    Rect, Response, RichText, Stroke, StrokeKind, Ui, vec2,
};
use files::{Look, Order};

use crate::thumbnails::Thumbnails;

const SIDEBAR_WIDTH: f32 = 232.0;
const REVEAL_LABEL: &str = if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show in Finder"
};

#[cfg(windows)]
fn reveal(path: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;

    // Explorer expects quotes around the path, with /select, outside them.
    let argument = format!("/select,\"{}\"", path.display());
    Command::new("explorer").raw_arg(argument).spawn()?;
    Ok(())
}

#[cfg(not(windows))]
fn reveal(path: &Path) -> io::Result<()> {
    Command::new("/usr/bin/open")
        .args(["-R", "--"])
        .arg(path)
        .spawn()?;
    Ok(())
}

/// What the screen cannot do itself.
pub enum Request {
    Open(PathBuf),
    OpenInNewWindow(PathBuf),
    New(DocumentKind),
    Settings,
    ToggleTheme,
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
    Recent,
    Starred,
    Folder(PathBuf),
    Trash,
}

/// What was clicked. It happens after drawing, because it can change what is drawn.
enum Action {
    Show(Place),
    /// Creates a folder inside of this one.
    NewFolder(PathBuf),
    StartRenaming(PathBuf),
    Rename(PathBuf, String),
    Star(PathBuf, bool),
    Discard(PathBuf),
    Restore(Trashed),
    /// Asks before everything in the trash is deleted.
    EmptyTrash,
    DeleteForever(Vec<Trashed>),
    Duplicate(PathBuf),
    /// Shows it in the file manager.
    Reveal(PathBuf),
    /// Moves the first one into the second one.
    Move(PathBuf, PathBuf),
    Ask(Request),
}

#[derive(Clone, Copy)]
enum Choice {
    Open,
    OpenInNewWindow,
    Rename,
    Duplicate,
    Star,
    Reveal,
    Discard,
}

/// The designs, and what is in the trash.
type Scanned = (io::Result<Listing>, Vec<Trashed>);

pub struct LibraryScreen {
    /// Unknown before the first start is finished.
    root: Option<PathBuf>,
    /// `None` while the folder is read for the first time.
    listing: Option<Scanned>,
    /// Large folders and network drives are slow, so another thread reads them.
    scanning: Option<Receiver<Scanned>>,
    /// A change during a scan could be missed. So another one follows.
    is_outdated: bool,
    place: Place,
    search: String,
    index: Index,
    selected: Option<PathBuf>,
    /// With the name that was typed so far.
    renaming: Option<(PathBuf, String)>,
    dragged: Option<PathBuf>,
    /// Whether the trash will be emptied is a question on the screen.
    is_asking: bool,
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
            search: String::new(),
            index: Index::default(),
            selected: None,
            renaming: None,
            dragged: None,
            is_asking: false,
            look: Look::Grid,
            order: Order::Newest,
            thumbnails: Thumbnails::new(ctx),
        }
    }

    /// Where new designs go.
    pub fn folder(&self) -> Option<&Path> {
        match &self.place {
            Place::Folder(folder) => Some(folder),
            _ => self.root.as_deref(),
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
            if let (Place::Folder(folder), Ok(listing)) = (&self.place, &listing.0)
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
            self.index = Index::load(root);
            let (send, receive) = channel();
            let (root, ctx) = (root.clone(), ctx.clone());
            thread::spawn(move || {
                // Fails when the app closed in the meantime.
                let _ = send.send((scan(&root), trash(&root)));
                ctx.request_repaint();
            });
            self.scanning = Some(receive);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, theme: &Theme) -> Option<Request> {
        self.scan(ui.ctx());
        let frame = Frame::new().fill(theme.surface_panel);
        let page = Frame::new()
            .fill(theme.surface_app)
            .inner_margin(Margin::same(space::XL as i8));
        let Some(root) = self.root.clone() else {
            let panel = CentralPanel::no_frame().frame(page);
            return panel.show(ui, |ui| welcome(ui, &theme.on_app())).inner;
        };
        // Taken out, so the parts below can change the rest of the screen.
        let listing = self.listing.take();
        let folders = match &listing {
            Some((Ok(listing), _)) => &listing.folders[..],
            _ => &[],
        };
        let sidebar = Panel::left("library places")
            .exact_size(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(frame.inner_margin(Margin::same(space::S as i8)))
            .show(ui, |ui| self.sidebar(ui, theme, &root, folders));
        let files = CentralPanel::no_frame().frame(page).show(ui, |ui| {
            self.files(ui, &theme.on_app(), &root, listing.as_ref())
        });
        let question = self.ask(ui.ctx(), theme, &listing);
        self.listing = listing;
        self.drag(ui);
        sidebar
            .inner
            .or(files.inner)
            .or(question)
            .and_then(|action| self.act(action))
    }

    fn act(&mut self, action: Action) -> Option<Request> {
        let root = self.root.clone()?;
        let result = match action {
            Action::Ask(request) => return Some(request),
            Action::Show(place) => {
                self.place = place;
                self.search.clear();
                self.selected = None;
                return None;
            }
            Action::Star(path, star) => {
                let changed = Index::set_star(&root, &path, star);
                return self.update_index(changed);
            }
            Action::Reveal(path) => {
                return reveal(&path)
                    .err()
                    .map(|error| Request::Tell(error.to_string()));
            }
            Action::EmptyTrash => {
                self.is_asking = true;
                return None;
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
                rename(&path, &name).inspect(|new| self.follow(&root, &path, new))
            }
            Action::Duplicate(path) => duplicate(&path).inspect(|new| {
                self.selected = Some(new.clone());
            }),
            Action::Discard(path) => discard(&root, &path).map(|()| path),
            Action::Restore(trashed) => restore(&root, &trashed),
            Action::DeleteForever(trashed) => delete_forever(&trashed).map(|()| root),
            Action::Move(path, folder) => {
                move_into(&path, &folder).inspect(|new| self.follow(&root, &path, new))
            }
        };
        self.is_outdated = true;
        result.err().map(|error| Request::Tell(error.to_string()))
    }

    /// Asks before the trash is emptied.
    fn ask(&mut self, ctx: &Context, theme: &Theme, listing: &Option<Scanned>) -> Option<Action> {
        let (_, trashed) = listing.as_ref().filter(|_| self.is_asking)?;
        let text = match trashed.len() {
            1 => "“{}” will be deleted for good.".replace("{}", &name(&trashed[0].path)),
            count => format!("{count} designs and folders will be deleted for good."),
        };
        let choices = [
            (true, "Delete for good", ButtonKind::Danger),
            (false, "Cancel", ButtonKind::Secondary),
        ];
        let answer = dialog(ctx, theme, "Empty the trash?", &text, &choices)?;
        self.is_asking = false;
        answer.then(|| Action::DeleteForever(trashed.clone()))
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
        let outline = Stroke::new(2.0, theme.accent_line);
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
        let root = self.root.as_deref()?;
        let is_starred = self.index.is_starred(root, path);
        if is_file {
            items.insert(1, item(Choice::OpenInNewWindow, "Open in new window", ""));
            let label = if is_starred {
                "Remove star"
            } else {
                "Add star"
            };
            items.push(item(Choice::Star, label, ""));
            items.push(item(Choice::Duplicate, "Duplicate", ""));
        }
        items.push(item(Choice::Reveal, REVEAL_LABEL, ""));
        items.push(item(Choice::Discard, "Move to trash", "Delete"));
        let is_clicked = response.secondary_clicked();
        let path = path.to_owned();
        Some(
            match context_menu(ui, theme, response, is_clicked, || vec![items])? {
                Choice::Open if is_file => Action::Ask(Request::Open(path)),
                Choice::Open => Action::Show(Place::Folder(path)),
                Choice::OpenInNewWindow => Action::Ask(Request::OpenInNewWindow(path)),
                Choice::Rename => Action::StartRenaming(path),
                Choice::Duplicate => Action::Duplicate(path),
                Choice::Star => Action::Star(path, !is_starred),
                Choice::Reveal => Action::Reveal(path),
                Choice::Discard => Action::Discard(path),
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

    /// Remembers that a design was opened.
    pub fn opened(&mut self, path: &Path) -> Option<Request> {
        let changed = Index::opened(self.root.as_deref()?, path);
        self.update_index(changed)
    }

    fn update_index(&mut self, changed: Result<Index, FileError>) -> Option<Request> {
        match changed {
            Ok(index) => self.index = index,
            Err(error) => return Some(Request::Tell(error.to_string())),
        }
        None
    }

    /// Stays in a folder that has moved, and keeps the star.
    fn follow(&mut self, root: &Path, old: &Path, new: &Path) {
        if let Ok(index) = Index::moved(root, old, new) {
            self.index = index;
        }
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
        RichText::new("Welcome to DraftNook").font(fonts::semibold(fonts::size::SCREEN_TITLE)),
    );
    ui.add_space(space::S);
    ui.label("Your designs are normal files in a normal folder. Which one should it be?");
    ui.add_space(space::L);
    let suggested = crate::settings::suggested_library();
    let mut request = None;
    if let Some(path) = &suggested {
        ui.weak(path.display().to_string());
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

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_ui::tokens::DARK;
    use eframe::egui::{Modifiers, PointerButton, Pos2, RawInput, pos2};
    use std::fs;
    use std::time::Duration;

    /// The first card, and the first project on the left.
    const CARD: Pos2 = pos2(400.0, 250.0);
    const PROJECT: Pos2 = pos2(100.0, 218.0);

    struct Test {
        ctx: Context,
        time: f64,
        root: PathBuf,
        screen: LibraryScreen,
    }

    impl Test {
        /// With the file "A.dnk" and the empty project "Clients".
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("draftnook-{}-{name}", std::process::id()));
            fs::create_dir_all(root.join("Clients")).unwrap();
            fs::write(root.join("A.dnk"), "test").unwrap();
            let ctx = Context::default();
            draftnook_ui::apply(&ctx, &DARK, draftnook_text::INTER);
            let screen = LibraryScreen::new(&ctx, Some(root.clone()));
            let mut test = Self {
                ctx,
                time: 0.0,
                root,
                screen,
            };
            test.wait();
            test
        }

        /// Until the other thread has read the folder.
        fn wait(&mut self) {
            for _ in 0..500 {
                self.frame(vec![]);
                if self.screen.scanning.is_none() {
                    return self.frame(vec![]);
                }
                thread::sleep(Duration::from_millis(10));
            }
            panic!("the folder was not read");
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.1;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 600.0))),
                time: Some(self.time),
                events,
                ..RawInput::default()
            };
            let output = self.ctx.run_ui(input, |ui| {
                self.screen.show(ui, &DARK);
            });
            output.drop_without_applying_deltas();
        }

        fn button(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }

        fn press(&mut self, key: Key) {
            for pressed in [true, false] {
                self.frame(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_card_can_be_dragged_into_a_project() {
        let mut test = Test::new("library-drag");
        test.frame(vec![Event::PointerMoved(CARD)]);
        test.button(CARD, true);
        test.frame(vec![Event::PointerMoved(CARD.lerp(PROJECT, 0.5))]);
        test.frame(vec![Event::PointerMoved(PROJECT)]);
        assert!(test.screen.dragged.is_some());
        test.button(PROJECT, false);
        assert!(test.root.join("Clients/A.dnk").exists());
        assert!(test.screen.dragged.is_none());
    }

    #[test]
    fn a_card_can_be_renamed() {
        let mut test = Test::new("library-rename");
        test.frame(vec![Event::PointerMoved(CARD)]);
        test.button(CARD, true);
        test.button(CARD, false);
        test.press(Key::F2);
        // The field gets the focus and chooses its text.
        for _ in 0..3 {
            test.frame(vec![]);
        }
        test.frame(vec![Event::Text("New".to_owned())]);
        test.press(Key::Enter);
        assert!(test.root.join("New.dnk").exists());
    }
}
