//! The design editor (S-2): rail, left panel, inspector, and the canvas with its toolbar.

mod canvas_area;
mod commands;
mod files;
mod library;
mod saving;
mod shared;
mod side_panels;
mod tabs;
mod toolbar;

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use canvas_area::Renaming;
use commands::WITHOUT_CANVAS;
use draftnook_doc::{Document, DocumentKind, NodeId};
use draftnook_editor::{Command, Edit, Editor, PastePlace};
use draftnook_file::Recovery;
use draftnook_mcp::Design;
use draftnook_scene::Scene;
use draftnook_text::Fonts;
use draftnook_ui::Theme;
use draftnook_ui::tokens::{radius, space};
use eframe::egui::{
    CentralPanel, Color32, Context, Frame, Key, Margin, Panel, Popup, Pos2, Rect, Stroke,
    StrokeKind, Ui,
};
use files::{CurrentFile, Message, Question};
use side_panels::LeftPanel;
use tabs::{TabId, TabSlot};

use crate::agents::Agents;
use crate::canvas::{Canvas, board, overlay};
use crate::dialogs::deleting::Deleting;
use crate::dialogs::libraries::LibrariesDialog;
use crate::dialogs::missing_fonts::MissingFonts;
use crate::dialogs::publish::PublishDialog;
use crate::dialogs::renaming::RenamingDialog;
use crate::dialogs::settings::{self, SettingsDialog};
use crate::dialogs::shortcuts::ShortcutsDialog;
use crate::dialogs::simplify::SimplifyDialog;
use crate::dialogs::tokens::TokensDialog;
use crate::dialogs::updates::UpdatesDialog;
use crate::exporter::Exporter;
use crate::google_drive::GoogleDrive;
use crate::importer::Importer;
use crate::panels::agents::AgentsPanel;
use crate::panels::assets;
use crate::panels::dev_mode::DevPanel;
use crate::panels::icons;
use crate::panels::layers::LayerTree;
use crate::panels::pages::PageList;
use crate::panels::slides::{self, SlideList};
use crate::panels::tools::Tools;
use crate::previews::Previews;
use crate::saver::{Saver, Timer};
use crate::screens::library::{LibraryScreen, Request};
use crate::screens::present::Present;
use crate::screens::slideshow::Slideshow;
use crate::screens::variables::VariablesScreen;
use crate::settings::Settings;
use crate::shortcuts;

const RAIL_WIDTH: f32 = 52.0;
const LEFT_PANEL_WIDTH: f32 = 248.0;
const INSPECTOR_WIDTH: f32 = 320.0;
/// Narrower than this, the header (tabs, play and more) would not fit on one line.
const INSPECTOR_WIDTHS: std::ops::RangeInclusive<f32> = 240.0..=400.0;
/// At the smallest window size the canvas keeps a usable width between both panels.
const PANEL_WIDTHS: std::ops::RangeInclusive<f32> = 200.0..=320.0;

const NOTES_HEIGHT: f32 = 96.0;
const NOTES_HEIGHTS: std::ops::RangeInclusive<f32> = 48.0..=320.0;

pub struct EditorApp {
    theme: Theme,
    canvas: Canvas,
    editor: Editor,
    file: CurrentFile,
    /// A command for a file that waits for the end of the frame.
    file_command: Option<Command>,
    /// Set while the app waits for an answer.
    question: Option<Question>,
    message: Option<Message>,
    /// Fixed error message shown in the editor when Google Drive sync fails.
    drive_error: Option<String>,
    fonts: Arc<Fonts>,
    /// Runs while the installed fonts are read.
    font_loader: Option<JoinHandle<()>>,
    /// Whether the fonts of the document were compared with the installed ones.
    fonts_checked: bool,
    missing_fonts: Option<MissingFonts>,
    deleting: Option<Deleting>,
    renaming_dialog: Option<RenamingDialog>,
    simplify_dialog: Option<SimplifyDialog>,
    publish_dialog: Option<PublishDialog>,
    libraries_dialog: Option<LibrariesDialog>,
    updates_dialog: Option<UpdatesDialog>,
    tokens_dialog: Option<TokensDialog>,
    shortcuts_dialog: Option<ShortcutsDialog>,
    about_dialog: bool,
    importer: Importer,
    exporter: Exporter,
    saver: Saver,
    save_timer: Timer,
    /// Where copies of unsaved work go. Tests and tools run without one.
    recovery: Option<Recovery>,
    settings: Settings,
    /// As this window has read or written them the last time.
    saved_settings: Settings,
    agents: Agents,
    google_drive: GoogleDrive,
    #[cfg(target_os = "macos")]
    macos_menu: Option<crate::macos_menu::MacOsMenu>,
    present: Option<Present>,
    slideshow: Option<Slideshow>,
    settings_dialog: Option<SettingsDialog>,
    /// Whether their key was pressed again.
    closes_settings: bool,
    /// Tests and tools run without one, so they do not change the real settings.
    settings_path: Option<PathBuf>,
    library: Option<LibraryScreen>,
    library_request: Option<Request>,
    /// Whether the library is shown instead of the editor.
    in_library: bool,
    /// Open document tabs; the mounted tab's state lives directly in `EditorApp`.
    tabs: Vec<TabSlot>,
    active_tab: Option<TabId>,
    next_tab_id: TabId,
    /// Remaining tabs queued by Close Others / Close All.
    pending_close: Vec<TabId>,
    /// Tab currently being dragged horizontally to reorder.
    tab_drag: Option<TabId>,
    /// The title that the window has now.
    title: String,
    quitting: bool,
    /// Where the text goes that was requested from the clipboard, and in which frame.
    paste_place: (PastePlace, u64),
    show_palette: bool,
    /// What was chosen in the palette, the last one first.
    recent: Vec<Command>,
    /// Runs in the next frame. Until then, the palette still blocks the clipboard.
    chosen: Option<Command>,
    left_panel: Option<LeftPanel>,
    assets: assets::Assets,
    icons: icons::IconsPanel,
    previews: Previews,
    /// Replaces the canvas while it is open.
    variables: Option<VariablesScreen>,
    /// A component that was dropped, and where.
    dropped: Option<(NodeId, Pos2)>,
    /// An icon that was dropped, and where.
    dropped_icon: Option<(icons::PlacedIcon, Pos2)>,
    agents_panel: AgentsPanel,
    page_list: PageList,
    slide_list: SlideList,
    /// Whether a deck shows its layers in the place of its slides.
    shows_layers: bool,
    tools: Tools,
    layer_tree: LayerTree,
    dev_panel: DevPanel,
    renaming: Option<Renaming>,
    /// What the handles on the canvas changed. Applied in the next frame.
    canvas_edit: Option<Edit>,
    /// Nothing but the canvas is visible.
    hides_interface: bool,
    /// Figma-style Hand (H) pan mode on the canvas.
    hand_tool: bool,
    /// Layer currently hovered on the canvas (reflected in the Layers panel).
    hovered_on_canvas: Option<NodeId>,
    /// Layer currently hovered in the Layers panel (highlighted on the canvas).
    hovered_in_tree: Option<NodeId>,
    /// Floating Cmd+Right-Click "Select layer" stack popup: anchor + layers front-to-back.
    select_layer_menu: Option<(Pos2, Vec<NodeId>)>,
    /// Layer hovered inside the "Select layer" stack popup.
    menu_hovered: Option<NodeId>,
    /// What the outline view shows, and the scene and the zoom that it belongs to.
    outlines: Option<(Arc<Scene>, f64, Arc<Scene>)>,
    /// An index in `SHAPES`.
    last_shape: usize,
    /// The same for each group in the toolbar of a board.
    last_tools: [usize; board::TOOLS.len()],
}

impl EditorApp {
    pub fn new(ctx: &Context, theme: Theme, document: Document) -> Self {
        let fonts = Arc::new(Fonts::new());
        Self {
            theme,
            canvas: Canvas::new(ctx),
            editor: Editor::with_fonts(document, Arc::clone(&fonts)),
            file: CurrentFile::default(),
            file_command: None,
            question: None,
            message: None,
            drive_error: None,
            font_loader: None,
            fonts_checked: false,
            missing_fonts: None,
            deleting: None,
            renaming_dialog: None,
            simplify_dialog: None,
            publish_dialog: None,
            libraries_dialog: None,
            updates_dialog: None,
            tokens_dialog: None,
            shortcuts_dialog: None,
            about_dialog: false,
            importer: Importer::new(),
            exporter: Exporter::default(),
            saver: Saver::new(ctx, Arc::clone(&fonts)),
            save_timer: Timer::default(),
            fonts,
            recovery: None,
            settings: Settings::default(),
            saved_settings: Settings::default(),
            agents: Agents::default(),
            google_drive: GoogleDrive::new(
                ctx,
                crate::settings::data_folder().map(|folder| folder.join("google_drive.json")),
            ),
            #[cfg(target_os = "macos")]
            macos_menu: None,
            present: None,
            slideshow: None,
            settings_dialog: None,
            closes_settings: false,
            settings_path: None,
            library: None,
            library_request: None,
            in_library: false,
            tabs: vec![],
            active_tab: None,
            next_tab_id: 1,
            pending_close: vec![],
            tab_drag: None,
            title: String::new(),
            quitting: false,
            paste_place: Default::default(),
            show_palette: false,
            recent: vec![],
            chosen: None,
            left_panel: Some(LeftPanel::File),
            assets: assets::Assets::default(),
            icons: icons::IconsPanel::default(),
            previews: Previews::default(),
            variables: None,
            dropped: None,
            dropped_icon: None,
            agents_panel: AgentsPanel::default(),
            page_list: PageList::default(),
            slide_list: SlideList::default(),
            shows_layers: false,
            tools: Tools::default(),
            layer_tree: LayerTree::default(),
            dev_panel: DevPanel::default(),
            renaming: None,
            canvas_edit: None,
            hides_interface: false,
            hand_tool: false,
            hovered_on_canvas: None,
            hovered_in_tree: None,
            select_layer_menu: None,
            menu_hovered: None,
            outlines: None,
            last_shape: 0,
            last_tools: [0; board::TOOLS.len()],
        }
    }

    /// Installs the native macOS menu bar on the main thread.
    #[cfg(target_os = "macos")]
    pub fn install_macos_menu(&mut self, ctx: &Context) {
        self.macos_menu = crate::macos_menu::MacOsMenu::install(ctx);
    }

    pub(super) fn open_settings(&mut self, tab: settings::Tab) {
        if let Some(dialog) = &mut self.settings_dialog {
            dialog.show_tab(tab);
        } else {
            self.settings_dialog = Some(SettingsDialog::new(&self.settings, tab));
        }
    }

    #[cfg(target_os = "macos")]
    fn handle_macos_menu(&mut self, ctx: &Context) {
        let actions = match &self.macos_menu {
            Some(menu) => menu.poll(),
            None => return,
        };
        for action in actions {
            match action {
                crate::macos_menu::MenuAction::ConnectAgents => {
                    self.open_settings(settings::Tab::Agents);
                }
                crate::macos_menu::MenuAction::ShowAgentsPanel => {
                    if self.in_library {
                        self.open_settings(settings::Tab::Agents);
                    } else {
                        self.left_panel = Some(LeftPanel::Agents);
                        self.variables = None;
                        self.hides_interface = false;
                    }
                }
                crate::macos_menu::MenuAction::ConnectGoogleDrive => {
                    self.open_settings(settings::Tab::GoogleDrive);
                }
                crate::macos_menu::MenuAction::SyncGoogleDrive => {
                    if self.google_drive.is_connected()
                        && let Some(path) = self.file.path.clone()
                    {
                        self.google_drive.sync_now(path);
                    } else {
                        self.open_settings(settings::Tab::GoogleDrive);
                    }
                }
                crate::macos_menu::MenuAction::Command(command) => {
                    if self.in_library {
                        match command {
                            Command::Settings | Command::ToggleTheme | Command::Shortcuts => {
                                self.run(ctx, command);
                            }
                            Command::NewFile
                            | Command::NewBoard
                            | Command::NewDeck
                            | Command::OpenFile
                            | Command::NewWindow => {
                                self.file_command = Some(command);
                            }
                            _ => {}
                        }
                    } else {
                        self.run(ctx, command);
                    }
                }
            }
        }
    }

    /// Reads the installed fonts in the background. Until then, everything is Inter.
    pub fn load_fonts(&mut self, ctx: &Context) {
        let (fonts, ctx) = (Arc::clone(&self.fonts), ctx.clone());
        self.font_loader = Some(thread::spawn(move || {
            fonts.load_installed();
            ctx.request_repaint();
        }));
    }

    fn finish_loading_fonts(&mut self) {
        if self
            .font_loader
            .take_if(|loader| loader.is_finished())
            .is_some()
        {
            self.editor.fonts_changed();
        }
        if self.font_loader.is_none() && !self.fonts_checked {
            self.fonts_checked = true;
            self.missing_fonts = MissingFonts::find(&self.editor);
        }
    }

    fn variables(&mut self, ui: &mut Ui, keys_are_taken: bool, escape_is_taken: bool) {
        if !keys_are_taken {
            let commands = shortcuts::pressed(ui).into_iter();
            for command in commands.filter(|command| WITHOUT_CANVAS.contains(command)) {
                self.run(ui.ctx(), command);
            }
        }
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        let is_blocked = keys_are_taken || escape_is_taken || shortcuts::are_blocked(ui);
        if let Some(screen) = &mut self.variables {
            let stay = screen.show(ui, &self.theme, &mut self.editor);
            if let Some(deletion) = screen.deletion.take() {
                self.deleting = Deleting::start(&mut self.editor, deletion);
            }
            if !stay || (escape && !is_blocked) {
                self.variables = None;
            }
        }
    }

    fn is(&self, kind: DocumentKind) -> bool {
        self.editor.document().kind() == kind
    }

    /// What is visible behind the layers. The outline view ignores the color of the page.
    fn canvas_color(&self) -> Color32 {
        let color = self.theme.canvas_background;
        match self.editor.shown().page(self.editor.page()) {
            Some(page) if !self.editor.shows_outlines() => {
                color.blend(overlay::color32(page.background))
            }
            _ => color,
        }
    }

    fn floating(&self, ui: &Ui, rect: Rect) {
        let shadow = self.theme.shadow().as_shape(rect, radius::TOOLBAR);
        ui.painter().add(shadow);
        ui.painter().rect(
            rect,
            radius::TOOLBAR,
            self.theme.surface_panel,
            Stroke::new(1.0, self.theme.border_subtle),
            StrokeKind::Inside,
        );
    }
}

/// A press outside of the focused text field ends typing right away. Without this, the
/// press would select another layer first, and the typed value would be lost.
fn leave_text_field(ui: &Ui) {
    let Some(id) = ui.memory(|memory| memory.focused()) else {
        return;
    };
    let pressed = ui.input(|input| {
        let pointer = &input.pointer;
        pointer
            .any_pressed()
            .then(|| pointer.interact_pos())
            .flatten()
    });
    if ui.ctx().text_edit_focused()
        && let Some(pointer) = pressed
        && let Some(field) = ui.ctx().read_response(id)
        && !field.rect.contains(pointer)
    {
        ui.memory_mut(|memory| memory.surrender_focus(id));
    }
}

impl eframe::App for EditorApp {
    // Before each frame, and also while the window is minimized.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // Before the frame, so that it never mixes two themes.
        if self.theme != *self.settings.theme.colors() {
            self.theme = self.settings.theme.colors().clone();
            draftnook_ui::apply_theme(ctx, &self.theme);
            self.outlines = None;
        }
        self.agents.update(ctx, &mut self.settings);
        let drive_poll = self.google_drive.poll();
        if drive_poll.just_connected {
            self.drive_error = None;
            if let Some(path) = self.file.path.clone() {
                self.google_drive.sync_if_enabled(path);
            } else {
                self.google_drive.ensure_folder_now();
            }
        }
        if drive_poll.synced {
            self.drive_error = None;
        }
        if let Some(path) = drive_poll.downloaded {
            self.drive_error = None;
            self.open(path);
        }
        if let Some(error) = drive_poll.error {
            self.drive_error = Some(error);
        }
        let (editor, theme) = (&self.editor, &self.theme);
        self.present
            .take_if(|present| !present.show(ctx, theme, editor));
        self.slideshow.take_if(|slideshow| !slideshow.show(ctx));
        // Somebody who types in another program has left this text.
        let is_here = ctx.input(|input| input.viewport().focused) != Some(false);
        let is_typing = self.editor.is_typing() && is_here;
        if self.editor.is_dragging() || is_typing {
            return;
        }
        let name = self.file.name();
        let design = Design::new(&mut self.editor, &name);
        self.agents.answer((!self.in_library).then_some(design));
    }

    // The order matters: each panel takes its part of the space that is left, and the
    // canvas gets the rest.
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        leave_text_field(ui);
        #[cfg(target_os = "macos")]
        self.handle_macos_menu(ui.ctx());
        self.close_with_same_key(ui);
        self.handle_tab_shortcuts(ui);
        self.tab_bar(ui);
        if self.in_library {
            self.library(ui);
            self.handle_files(ui.ctx(), frame);
            return;
        }
        // Esc closes an open menu or stops picking a color. The same key press must not
        // clear the selection as well.
        let escape_is_taken =
            Popup::is_any_open(ui.ctx()) || draftnook_ui::eyedropper::is_picking(ui.ctx());
        // Enter finishes a text field, which then is not focused anymore. The same key
        // press must not run a command as well.
        let keys_are_taken = ui.ctx().text_edit_focused();
        let panel = Frame::new()
            .fill(self.theme.surface_panel)
            .inner_margin(Margin::same(space::S as i8));

        if !self.hides_interface || self.variables.is_some() {
            Panel::left("rail")
                .exact_size(RAIL_WIDTH)
                .resizable(false)
                .frame(panel)
                .show(ui, |ui| self.rail(ui));
        }
        if self.variables.is_some() {
            CentralPanel::no_frame()
                .frame(panel)
                .show(ui, |ui| self.variables(ui, keys_are_taken, escape_is_taken));
            self.palette(ui.ctx());
            self.handle_files(ui.ctx(), frame);
            return;
        }
        // Before everything that can change the selection, so typed values still reach the
        // layers they were meant for.
        // The edge that resizes a panel is a stop for Tab in egui, but the keys do nothing
        // there. Without the edge in the frame of the key press, Tab goes past it.
        let has_edges = !ui.input(|input| input.key_pressed(Key::Tab));
        if !self.hides_interface {
            Panel::right("inspector")
                .default_size(INSPECTOR_WIDTH)
                .size_range(INSPECTOR_WIDTHS)
                .resizable(has_edges)
                .frame(panel)
                .show(ui, |ui| {
                    self.inspector(ui);
                    ui.take_available_space();
                });
        }
        if let Some(open) = self.left_panel.filter(|_| !self.hides_interface) {
            Panel::left("left_panel")
                .default_size(LEFT_PANEL_WIDTH)
                .size_range(PANEL_WIDTHS)
                .resizable(has_edges)
                .frame(panel)
                .show(ui, |ui| {
                    if open == LeftPanel::Agents {
                        return self.agents_panel(ui);
                    }
                    self.file_menu(ui);
                    match open {
                        LeftPanel::Assets => return self.assets(ui),
                        LeftPanel::Icons => return self.icons(ui),
                        LeftPanel::Tools => {
                            return self.tools.show(ui, &self.theme, &mut self.editor);
                        }
                        LeftPanel::File | LeftPanel::Agents => {}
                    }
                    if let Some(command) = self.file_panel(ui) {
                        self.run(ui.ctx(), command);
                    }
                });
        }
        if self.is(DocumentKind::Deck) && !self.hides_interface {
            Panel::bottom("notes")
                .default_size(NOTES_HEIGHT)
                .size_range(NOTES_HEIGHTS)
                .resizable(has_edges)
                .frame(panel)
                .show(ui, |ui| slides::notes(ui, &self.theme, &mut self.editor));
        }
        CentralPanel::no_frame()
            .frame(Frame::new().fill(self.canvas_color()))
            .show(ui, |ui| self.canvas(ui, keys_are_taken, escape_is_taken));
        self.palette(ui.ctx());
        self.handle_files(ui.ctx(), frame);
    }

    // Not called after a crash, so the recovery copy stays.
    #[cfg(windows)]
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.finish_exit();
    }

    // Not called after a crash, so the recovery copy stays.
    #[cfg(not(windows))]
    fn on_exit(&mut self) {
        self.finish_exit();
    }
}

impl EditorApp {
    fn finish_exit(&mut self) {
        self.saver.finish();
        if let Some(recovery) = self.recovery.take() {
            recovery.remove();
        }
    }
}
