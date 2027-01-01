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
    ButtonKind, Icon, MenuItem, Theme, context_menu, dialog, drop_shadow, fonts, large_button,
    rename_field, top_sheen,
};
use eframe::egui::{
    self, Align2, CentralPanel, Context, CursorIcon, Event, Frame, Id, Key, LayerId, Margin, Panel,
    Rect, Response, RichText, Stroke, StrokeKind, Ui, vec2,
};
use files::{Look, Order};

use crate::google_drive::{DriveFile, GoogleDrive};
use crate::thumbnails::Thumbnails;

const SIDEBAR_WIDTH: f32 = 240.0;
pub(crate) const REVEAL_LABEL: &str = if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show in Finder"
};

#[cfg(windows)]
pub(crate) fn reveal(path: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;

    // Explorer expects quotes around the path, with /select, outside them.
    let argument = format!("/select,\"{}\"", path.display());
    Command::new("explorer").raw_arg(argument).spawn()?;
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn reveal(path: &Path) -> io::Result<()> {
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
    NewInDrive(DocumentKind),
    About,
    Settings,
    ToggleTheme,
    /// Asks for a file that can be anywhere.
    OpenOther,
    /// Asks for another folder.
    ChooseFolder,
    UseFolder(PathBuf),
    ConnectGoogleDrive,
    CancelGoogleDriveSignIn,
    RefreshDriveFiles,
    OpenDriveFile(DriveFile),
    /// Something went wrong.
    Tell(String),
}

/// What the right side shows.
#[derive(Debug, Clone, PartialEq)]
enum Place {
    All,
    Recent,
    Starred,
    GoogleDrive,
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
    /// Asks before one item in the trash is deleted permanently.
    ConfirmDeleteOne(Trashed),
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

enum TrashConfirm {
    EmptyAll,
    DeleteOne(Trashed),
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
    /// Confirmation modal before permanently deleting from trash.
    confirm_trash: Option<TrashConfirm>,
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
            confirm_trash: None,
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

    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, drive: &GoogleDrive) -> Option<Request> {
        self.scan(ui.ctx());
        let frame = Frame::new().fill(theme.surface_panel);
        let page = Frame::new()
            .fill(theme.surface_app)
            .inner_margin(Margin::same(space::XL as i8));
        let root = self.root.clone();
        if root.is_none() && !drive.is_connected() {
            let panel = CentralPanel::no_frame().frame(page);
            return panel
                .show(ui, |ui| welcome(ui, &theme.on_app(), drive))
                .inner;
        }
        if root.is_none() && self.place != Place::GoogleDrive {
            self.place = Place::GoogleDrive;
        }
        // Taken out, so the parts below can change the rest of the screen.
        let listing = self.listing.take();
        let (folders, trash_count) = match &listing {
            Some((Ok(listing), trashed)) => (&listing.folders[..], trashed.len()),
            Some((Err(_), trashed)) => (&[][..], trashed.len()),
            None => (&[][..], 0),
        };
        let sidebar = Panel::left("library places")
            .exact_size(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(frame.inner_margin(Margin::same(space::S as i8)))
            .show(ui, |ui| {
                self.sidebar(ui, theme, root.as_deref(), folders, trash_count, drive)
            });
        // Crisp 1px vertical separator between sidebar and main workspace.
        let srect = sidebar.response.rect;
        ui.painter().line_segment(
            [srect.right_top(), srect.right_bottom()],
            Stroke::new(1.0, theme.border_subtle),
        );
        let files = CentralPanel::no_frame().frame(page).show(ui, |ui| {
            self.files(
                ui,
                &theme.on_app(),
                root.as_deref(),
                listing.as_ref(),
                drive,
            )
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
        match action {
            Action::Ask(request) => return Some(request),
            Action::Show(place) => {
                self.place = place;
                self.search.clear();
                self.selected = None;
                return None;
            }
            _ => {}
        }
        let root = self.root.clone()?;
        let result = match action {
            Action::Ask(_) | Action::Show(_) => unreachable!(),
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
                self.confirm_trash = Some(TrashConfirm::EmptyAll);
                return None;
            }
            Action::ConfirmDeleteOne(trashed) => {
                self.confirm_trash = Some(TrashConfirm::DeleteOne(trashed));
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

    /// Asks before items in trash are permanently deleted.
    fn ask(&mut self, ctx: &Context, theme: &Theme, listing: &Option<Scanned>) -> Option<Action> {
        let pending = self.confirm_trash.as_ref()?;
        match pending {
            TrashConfirm::EmptyAll => {
                let (_, trashed) = listing.as_ref()?;
                if trashed.is_empty() {
                    self.confirm_trash = None;
                    return None;
                }
                let text = match trashed.len() {
                    1 => format!(
                        "“{}” will be permanently deleted. This cannot be undone.",
                        name(&trashed[0].path)
                    ),
                    count => format!(
                        "{count} items in Trash will be permanently deleted. This cannot be undone."
                    ),
                };
                let choices = [
                    (true, "Empty trash", ButtonKind::Danger),
                    (false, "Cancel", ButtonKind::Secondary),
                ];
                let answer = dialog(ctx, theme, "Empty trash?", &text, &choices)?;
                self.confirm_trash = None;
                answer.then(|| Action::DeleteForever(trashed.clone()))
            }
            TrashConfirm::DeleteOne(item) => {
                let item_name = name(&item.path);
                let text = if item.is_folder {
                    format!(
                        "The folder “{item_name}” and everything inside it will be permanently deleted. This cannot be undone."
                    )
                } else {
                    format!("“{item_name}” will be permanently deleted and cannot be restored.")
                };
                let choices = [
                    (true, "Delete permanently", ButtonKind::Danger),
                    (false, "Cancel", ButtonKind::Secondary),
                ];
                let answer = dialog(ctx, theme, "Delete permanently?", &text, &choices)?;
                let item = match self.confirm_trash.take() {
                    Some(TrashConfirm::DeleteOne(item)) => item,
                    _ => return None,
                };
                answer.then(|| Action::DeleteForever(vec![item]))
            }
        }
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

/// The first start asks for a local folder or Google Drive connection.
fn welcome(ui: &mut Ui, theme: &Theme, drive: &GoogleDrive) -> Option<Request> {
    let mut request = None;
    let available = ui.available_size();
    ui.allocate_ui_with_layout(
        available,
        egui::Layout::centered_and_justified(egui::Direction::TopDown),
        |ui| {
            Frame::new()
                .fill(theme.surface_panel)
                .stroke(Stroke::new(1.0, theme.border_subtle))
                .corner_radius(radius::CARD)
                .shadow(theme.shadow())
                .inner_margin(Margin::same(28))
                .show(ui, |ui| {
                    ui.set_max_width(440.0);
                    ui.vertical_centered(|ui| {
                        let (badge, _) =
                            ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
                        drop_shadow(
                            ui,
                            badge,
                            radius::CARD,
                            3,
                            12,
                            theme.accent.gamma_multiply(0.32),
                        );
                        ui.painter()
                            .rect_filled(badge, radius::CARD, theme.accent);
                        top_sheen(ui, badge, radius::CARD, 0.35);
                        ui.painter().text(
                            badge.center(),
                            Align2::CENTER_CENTER,
                            char::from(Icon::Frame),
                            fonts::icon_font(24.0),
                            theme.text_on_accent,
                        );
                        ui.add_space(space::M);
                        ui.label(
                            RichText::new("Welcome to DraftNook")
                                .font(fonts::semibold(fonts::size::SCREEN_TITLE)),
                        );
                        ui.add_space(space::S);
                        ui.label(
                            RichText::new(
                                "Keep your designs in a local folder or connect Google Drive to sync inside a dedicated Draftnook folder.",
                            )
                            .color(theme.text_muted)
                            .line_height(Some(20.0)),
                        );
                        ui.add_space(space::L);
                        let suggested = crate::settings::suggested_library();
                        if let Some(path) = &suggested {
                            Frame::new()
                                .fill(theme.surface_app)
                                .stroke(Stroke::new(1.0, theme.border_subtle))
                                .corner_radius(radius::CONTROL)
                                .inner_margin(Margin::symmetric(space::M as i8, space::S as i8))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(path.display().to_string())
                                            .color(theme.text_primary),
                                    );
                                });
                            ui.add_space(space::M);
                        }
                        if let Some(path) = suggested
                            && large_button(
                                ui,
                                theme,
                                Icon::Folder,
                                "Use this folder",
                                ButtonKind::Primary,
                            )
                            .clicked()
                        {
                            request = Some(Request::UseFolder(path));
                        }
                        ui.add_space(space::S);
                        if large_button(
                            ui,
                            theme,
                            Icon::FolderPlus,
                            "Choose another folder…",
                            ButtonKind::Secondary,
                        )
                        .clicked()
                        {
                            request = Some(Request::ChooseFolder);
                        }
                        ui.add_space(space::M);
                        let (sep, _) =
                            ui.allocate_exact_size(vec2(320.0, 1.0), egui::Sense::hover());
                        ui.painter().line_segment(
                            [sep.left_center(), sep.right_center()],
                            Stroke::new(1.0, theme.border_subtle),
                        );
                        ui.add_space(space::M);
                        if drive.is_connecting() {
                            ui.label(
                                RichText::new("Complete sign-in in your browser…")
                                    .color(theme.text_primary),
                            );
                            ui.add_space(space::S);
                            if large_button(
                                ui,
                                theme,
                                Icon::X,
                                "Cancel sign-in",
                                ButtonKind::Secondary,
                            )
                            .clicked()
                            {
                                request = Some(Request::CancelGoogleDriveSignIn);
                            }
                        } else {
                            if large_button(
                                ui,
                                theme,
                                Icon::Cloud,
                                "Connect Google Drive",
                                ButtonKind::Secondary,
                            )
                            .clicked()
                            {
                                request = Some(Request::ConnectGoogleDrive);
                            }
                            ui.add_space(space::XS);
                            ui.label(
                                RichText::new(
                                    "Scoped strictly to the Draftnook folder in Google Drive — other .dnk files are never read.",
                                )
                                .font(fonts::regular(fonts::size::LABEL))
                                .color(theme.text_muted)
                                .line_height(Some(17.0)),
                            );
                        }
                    });
                });
        },
    );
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
    const CARD: Pos2 = pos2(400.0, 310.0);
    const PROJECT: Pos2 = pos2(100.0, 359.0);

    struct Test {
        ctx: Context,
        time: f64,
        root: PathBuf,
        screen: LibraryScreen,
        drive: GoogleDrive,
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
            let drive = GoogleDrive::new(&ctx, None);
            let mut test = Self {
                ctx,
                time: 0.0,
                root,
                screen,
                drive,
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
                self.screen.show(ui, &DARK, &self.drive);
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

    #[test]
    fn trash_view_renders_items_and_confirms_single_delete() {
        let mut test = Test::new("library-trash");
        let file = test.root.join("A.dnk");
        discard(&test.root, &file).unwrap();
        test.screen.refresh();
        test.wait();

        test.screen.place = Place::Trash;
        test.frame(vec![]);
        let trashed = test
            .screen
            .listing
            .as_ref()
            .expect("listing scanned")
            .1
            .clone();
        assert_eq!(trashed.len(), 1);

        // Requesting single-item permanent delete opens confirmation instead of deleting immediately.
        test.screen
            .act(Action::ConfirmDeleteOne(trashed[0].clone()));
        assert!(matches!(
            test.screen.confirm_trash,
            Some(TrashConfirm::DeleteOne(_))
        ));
        test.frame(vec![]);
        assert_eq!(trash(&test.root).len(), 1);

        // Restoring puts the file back in the library and clears trash.
        test.screen.confirm_trash = None;
        test.screen.act(Action::Restore(trashed[0].clone()));
        assert!(file.exists());
        assert!(trash(&test.root).is_empty());
    }
}
