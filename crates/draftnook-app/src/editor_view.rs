//! The design editor (S-2): rail, left panel, inspector, and the canvas with its toolbar.

mod files;
mod library;
mod shared;

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use draftnook_doc::kurbo::{Point, Size, Vec2};
use draftnook_doc::{Document, DocumentKind, NodeId};
use draftnook_editor::{COMMANDS, Command, Deletion, Edit, Editor, Modifiers, PastePlace, Tool};
use draftnook_export::Language;
use draftnook_file::Recovery;
use draftnook_mcp::Design;
use draftnook_scene::Scene;
use draftnook_text::Fonts;
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{
    ARROW_WIDTH, ButtonKind, Icon, MenuItem, PaletteResult, Theme, button, context_menu, fonts,
    icon_button, icon_menu, main_menu, menu_button, palette, rename_field, segmented_control,
    tool_button,
};
use eframe::egui::{
    Align, CentralPanel, ColorImage, Context, CursorIcon, Event, Frame, Key, Layout, Margin, Panel,
    PointerButton, Popup, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    ViewportCommand, WidgetInfo, vec2,
};

use crate::agents::Agents;
use crate::canvas::Canvas;
use crate::deleting::Deleting;
use crate::dev_panel::DevPanel;
use crate::exporter::{self, Exporter};
use crate::eyedropper;
use crate::frame_names::{self, FrameName};
use crate::importer::Importer;
use crate::layer_tree::LayerTree;
use crate::libraries_dialog::LibrariesDialog;
use crate::library_screen::{self, LibraryScreen};
use crate::missing_fonts::MissingFonts;
use crate::page_list::PageList;
use crate::present::Present;
use crate::previews::Previews;
use crate::publish_dialog::PublishDialog;
use crate::renaming_dialog::RenamingDialog;
use crate::saver::{Saver, Timer};
use crate::settings::Settings;
use crate::settings_dialog::SettingsDialog;
use crate::shortcuts_dialog::ShortcutsDialog;
use crate::simplify_dialog::SimplifyDialog;
use crate::slide_list::{self, SlideList};
use crate::slideshow::Slideshow;
use crate::tokens_dialog::TokensDialog;
use crate::tools::Tools;
use crate::updates_dialog::UpdatesDialog;
use crate::variables_screen::VariablesScreen;
use crate::{
    assets, board, grid_handles, handoff, inspector, menus, overlay, rulers, shortcuts, typing,
};
use files::{CurrentFile, Message, Question};
use inspector::{instance, styles};

/// Copied pictures stay sharp on screens with a high resolution.
const COPIED_SCALE: f64 = 2.0;
const RAIL_WIDTH: f32 = 56.0;
const PANEL_WIDTH: f32 = 240.0;
/// At the smallest window size the canvas keeps a usable width between both panels.
const PANEL_WIDTHS: std::ops::RangeInclusive<f32> = 200.0..=320.0;

const ALL_HIDDEN: &str = "All slides are hidden.";
const NOTES_HEIGHT: f32 = 96.0;
const NOTES_HEIGHTS: std::ops::RangeInclusive<f32> = 48.0..=320.0;

/// The shapes share one place in the toolbar, which shows the one that was used last.
const SHAPES: [(Command, Tool, Icon); 6] = [
    (Command::RectangleTool, Tool::Rectangle, Icon::Square),
    (Command::EllipseTool, Tool::Ellipse, Icon::Circle),
    (Command::LineTool, Tool::Line, Icon::Minus),
    (Command::ArrowTool, Tool::Arrow, Icon::ArrowUpRight),
    (Command::PolygonTool, Tool::Polygon, Icon::Triangle),
    (Command::StarTool, Tool::Star, Icon::Star),
];

const FRAME_PRESETS: [(&str, f64, f64); 3] = [
    ("Phone", 390.0, 844.0),
    ("Tablet", 768.0, 1024.0),
    ("Desktop", 1440.0, 1024.0),
];

/// Commands that make sense while something else is in the place of the canvas.
const WITHOUT_CANVAS: [Command; 19] = [
    Command::Present,
    Command::Palette,
    Command::Variables,
    Command::PublishLibrary,
    Command::Libraries,
    Command::ExportVariables,
    Command::ImportVariables,
    Command::NewFile,
    Command::NewBoard,
    Command::NewDeck,
    Command::OpenFile,
    Command::ShowLibrary,
    Command::NewWindow,
    Command::Settings,
    Command::Shortcuts,
    Command::Save,
    Command::SaveAs,
    Command::Undo,
    Command::Redo,
];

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
    importer: Importer,
    exporter: Exporter,
    saver: Saver,
    save_timer: Timer,
    /// Where copies of unsaved work go. Tests and tools run without one.
    recovery: Option<Recovery>,
    settings: Settings,
    agents: Agents,
    present: Option<Present>,
    slideshow: Option<Slideshow>,
    settings_dialog: Option<SettingsDialog>,
    /// Tests and tools run without one, so they do not change the real settings.
    settings_path: Option<PathBuf>,
    library: Option<LibraryScreen>,
    library_request: Option<library_screen::Request>,
    /// Whether the library is shown instead of the editor.
    in_library: bool,
    /// The title that the window has now.
    title: String,
    quitting: bool,
    /// Where the text goes that was requested from the clipboard.
    paste_place: PastePlace,
    show_palette: bool,
    /// What was chosen in the palette, the last one first.
    recent: Vec<Command>,
    /// Runs in the next frame. Until then, the palette still blocks the clipboard.
    chosen: Option<Command>,
    left_panel: Option<LeftPanel>,
    assets: assets::Assets,
    previews: Previews,
    /// Replaces the canvas while it is open.
    variables: Option<VariablesScreen>,
    /// A component that was dropped, and where.
    dropped: Option<(NodeId, Pos2)>,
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
    /// What the outline view shows, and the scene and the zoom that it belongs to.
    outlines: Option<(Arc<Scene>, f64, Arc<Scene>)>,
    /// An index in `SHAPES`.
    last_shape: usize,
    /// The same for each group in the toolbar of a board.
    last_tools: [usize; board::TOOLS.len()],
}

/// What the rail opens.
#[derive(Clone, Copy, PartialEq)]
enum LeftPanel {
    File,
    Assets,
    Tools,
}

/// The layer whose name is being typed.
struct Renaming {
    node: NodeId,
    name: String,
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
            importer: Importer::new(),
            exporter: Exporter::default(),
            saver: Saver::new(ctx, Arc::clone(&fonts)),
            save_timer: Timer::default(),
            fonts,
            recovery: None,
            settings: Settings::default(),
            agents: Agents::default(),
            present: None,
            slideshow: None,
            settings_dialog: None,
            settings_path: None,
            library: None,
            library_request: None,
            in_library: false,
            title: String::new(),
            quitting: false,
            paste_place: PastePlace::default(),
            show_palette: false,
            recent: vec![],
            chosen: None,
            left_panel: Some(LeftPanel::File),
            assets: assets::Assets::default(),
            previews: Previews::default(),
            variables: None,
            dropped: None,
            page_list: PageList::default(),
            slide_list: SlideList::default(),
            shows_layers: false,
            tools: Tools::default(),
            layer_tree: LayerTree::default(),
            dev_panel: DevPanel::default(),
            renaming: None,
            canvas_edit: None,
            hides_interface: false,
            outlines: None,
            last_shape: 0,
            last_tools: [0; board::TOOLS.len()],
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

    fn run(&mut self, ctx: &Context, command: Command) {
        if !self.editor.is_enabled(command) {
            return;
        }
        if !WITHOUT_CANVAS.contains(&command) {
            // Nobody could see what the command does.
            self.variables = None;
        }
        match command {
            Command::Variables => {
                self.editor.run(command);
                self.variables = match self.variables {
                    Some(_) => None,
                    None => Some(VariablesScreen::default()),
                };
            }
            Command::Rename if self.editor.selection().len() > 1 => {
                self.renaming_dialog = Some(RenamingDialog::new());
            }
            Command::Libraries => self.show_libraries(),
            Command::Find => {
                self.left_panel = Some(LeftPanel::Tools);
                self.tools.start_search();
            }
            Command::Simplify => self.simplify_dialog = Some(SimplifyDialog::new(&self.editor)),
            Command::Rename => {
                self.show_file_panel();
                self.shows_layers = true;
                self.layer_tree.rename_selected(&self.editor);
            }
            Command::RenamePage => {
                self.show_file_panel();
                self.page_list.rename_current(&self.editor);
            }
            Command::NewFile
            | Command::NewBoard
            | Command::NewDeck
            | Command::OpenFile
            | Command::ShowLibrary
            | Command::NewWindow
            | Command::Save
            | Command::SaveAs
            | Command::PlaceImage
            | Command::ImportVariables
            | Command::PublishLibrary => {
                self.file_command = Some(command);
            }
            Command::Export => {
                let files = exporter::all_files(self.editor.document());
                self.exporter.choose(files);
            }
            Command::ExportVariables => {
                self.exporter
                    .start(exporter::tokens(self.editor.document()));
            }
            Command::ExportPdf => {
                let document = self.editor.document();
                match exporter::frames(document, self.editor.page()) {
                    Some(file) => self.exporter.start(vec![file]),
                    None => {
                        self.message = Some(Message::new("This page has no frames.".to_owned()))
                    }
                }
            }
            Command::ExportSlides => {
                match exporter::slides(self.editor.document(), &self.file.name()) {
                    Some(file) => self.exporter.start(vec![file]),
                    None => self.message = Some(Message::new(ALL_HIDDEN.to_owned())),
                }
            }
            Command::ExportSlide => {
                let slide = self.editor.current_slide();
                let file = slide.and_then(|id| exporter::slide(self.editor.document(), id));
                self.exporter.start(Vec::from_iter(file));
            }
            Command::Present if self.is(DocumentKind::Deck) => {
                let fonts = Arc::clone(&self.fonts);
                self.slideshow = Slideshow::new(&self.editor, fonts, self.file.name());
                if self.slideshow.is_none() {
                    self.message = Some(Message::new(ALL_HIDDEN.to_owned()));
                }
            }
            Command::Present => {
                let title = format!("{} – Prototype", self.file.name());
                let (theme, fonts) = (self.theme.clone(), Arc::clone(&self.fonts));
                self.present = Some(Present::new(theme, &self.editor, fonts, title));
            }
            Command::Palette => self.show_palette = true,
            Command::ToggleInterface => self.hides_interface = !self.hides_interface,
            Command::Shortcuts => self.shortcuts_dialog = Some(ShortcutsDialog::default()),
            Command::Settings => self.settings_dialog = Some(SettingsDialog::new(&self.settings)),
            Command::PickColor => draftnook_ui::eyedropper::start(ctx),
            Command::Copy | Command::Cut => {
                if let Some(text) = self.editor.copy() {
                    ctx.copy_text(text);
                    self.editor.run(command);
                }
            }
            Command::CopyAsPng => {
                match draftnook_export::picture(&self.editor.selected_scene(), COPIED_SCALE) {
                    Ok(picture) => {
                        let size = [picture.width() as usize, picture.height() as usize];
                        let image = ColorImage::from_rgba_premultiplied(size, picture.data());
                        ctx.copy_image(image);
                    }
                    Err(error) => self.message = Some(Message::new(error.to_string())),
                }
            }
            Command::CopyAsSvg => {
                match draftnook_export::svg(&self.editor.selected_scene(), 1.0, false) {
                    Ok(exported) => {
                        ctx.copy_text(String::from_utf8_lossy(&exported.bytes).into_owned());
                        let notes = Vec::from_iter(exported.notes).join(", ");
                        if !notes.is_empty() {
                            self.message = Some(Message::new(format!("In the SVG, {notes}.")));
                        }
                    }
                    Err(error) => self.message = Some(Message::new(error.to_string())),
                }
            }
            Command::CopyAsCss => {
                let (document, fonts) = (self.editor.document(), self.editor.fonts());
                let ids = self.editor.selection().iter();
                let codes = ids
                    .filter_map(|id| draftnook_export::code(document, *id, fonts, Language::Css));
                let texts: Vec<_> = codes.map(|code| code.text).collect();
                ctx.copy_text(texts.join("\n"));
            }
            Command::Paste | Command::PasteInPlace | Command::PasteOver => {
                self.paste_place = match command {
                    Command::PasteInPlace => PastePlace::Same,
                    Command::PasteOver => PastePlace::OverSelection,
                    _ => PastePlace::Center,
                };
                // The text arrives as an event in the next frame.
                ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
            }
            Command::DevMode => {
                self.editor.run(command);
                self.renaming = None;
                if self.left_panel.is_some() {
                    self.left_panel = Some(LeftPanel::File);
                }
            }
            _ => self.editor.run(command),
        }
    }

    fn show_file_panel(&mut self) {
        self.left_panel = Some(LeftPanel::File);
        self.hides_interface = false;
    }

    /// The scene for the canvas.
    fn shown_scene(&mut self) -> Arc<Scene> {
        let scene = self.editor.scene();
        let zoom = self.editor.view.zoom();
        let is_current = |(from, at, _): &&(Arc<Scene>, f64, Arc<Scene>)| {
            Arc::ptr_eq(from, scene) && *at == zoom && self.editor.shows_outlines()
        };
        if let Some((_, _, outlines)) = self.outlines.as_ref().filter(is_current) {
            return Arc::clone(outlines);
        }
        let color = overlay::color(self.theme.canvas_text);
        let outlines = self.editor.outlines(color).map(Arc::new);
        let shown = Arc::clone(outlines.as_ref().unwrap_or(scene));
        self.outlines = outlines.map(|outlines| (Arc::clone(scene), zoom, outlines));
        shown
    }

    fn palette(&mut self, ctx: &Context) {
        if let Some(command) = self.chosen.take() {
            self.run(ctx, command);
        }
        if !self.show_palette {
            return;
        }
        let items: Vec<_> = COMMANDS
            .iter()
            .map(|info| menus::item(&self.editor, info.command))
            .collect();
        let find = |query: &str| {
            let found = self.editor.find_commands(query, &self.recent).into_iter();
            let index = |command| items.iter().position(|item| item.action == command);
            found.filter_map(index).collect()
        };
        let (hint, empty) = ("Search actions", "No matching action");
        let result = palette(ctx, &self.theme, hint, empty, &items, find);
        self.show_palette = result == PaletteResult::Open;
        if !self.show_palette {
            // Otherwise, the field would still get the keys of the next frame.
            ctx.memory_mut(|memory| memory.stop_text_input());
        }
        if let PaletteResult::Chosen(command) = result {
            self.recent.retain(|other| *other != command);
            self.recent.insert(0, command);
            self.chosen = Some(command);
            ctx.request_repaint();
        }
    }

    fn rail(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            let logo = icon_button(ui, &self.theme, Icon::Menu, "Main menu", None, false);
            let menus = menus::MAIN.iter();
            let menus =
                menus.map(|(name, commands)| (*name, menus::sections(&self.editor, commands)));
            let menus: Vec<_> = menus.collect();
            if let Some(command) = main_menu(ui, &self.theme, &logo, &menus) {
                self.run(ui.ctx(), command);
            }
            ui.add_space(space::S);
            for (panel, icon, name) in [
                (LeftPanel::File, Icon::File, "File"),
                (LeftPanel::Assets, Icon::Component, "Assets"),
                (LeftPanel::Tools, Icon::Wrench, "Tools"),
            ] {
                // Both exist to change something, and only a design has it.
                let has_all = self.editor.is_enabled(Command::Variables);
                if !has_all && panel != LeftPanel::File {
                    continue;
                }
                let is_open = self.left_panel == Some(panel) && self.variables.is_none();
                if icon_button(ui, &self.theme, icon, name, None, is_open).clicked() {
                    self.left_panel = (!is_open).then_some(panel);
                    self.variables = None;
                }
            }
            let is_open = self.variables.is_some();
            let name = Command::Variables.info().name;
            if self.editor.is_enabled(Command::Variables)
                && icon_button(ui, &self.theme, Icon::Variable, name, None, is_open).clicked()
            {
                self.run(ui.ctx(), Command::Variables);
            }
            let keys = Command::Shortcuts.info().shortcut();
            let icon = Icon::CircleQuestionMark;
            if icon_button(ui, &self.theme, icon, "Help", Some(keys), false).clicked() {
                self.run(ui.ctx(), Command::Shortcuts);
            }
            self.agents.sign(ui, &self.theme);
        });
    }

    fn assets(&mut self, ui: &mut Ui) {
        match self
            .assets
            .show(ui, &self.theme, &self.editor, &mut self.previews)
        {
            Some(assets::Request::Place(component, None)) => {
                self.editor.place_component(component, None);
            }
            Some(assets::Request::Place(component, Some(at))) => {
                self.dropped = Some((component, at));
            }
            Some(assets::Request::Show(component)) => self.editor.show_component(component),
            Some(assets::Request::Libraries) => self.show_libraries(),
            None => {}
        }
    }

    /// The pages and layers, or for a deck its slides or its layers.
    fn file_panel(&mut self, ui: &mut Ui) -> Option<Command> {
        let (theme, editor) = (&self.theme, &mut self.editor);
        if editor.document().kind() != DocumentKind::Deck {
            let page = self.page_list.show(ui, theme, editor);
            ui.separator();
            return page.or(self.layer_tree.show(ui, theme, editor));
        }
        let mut shown = Some(self.shows_layers);
        segmented_control(
            ui,
            theme,
            &mut shown,
            &[(false, "Slides"), (true, "Layers")],
        );
        self.shows_layers = shown.unwrap_or_default();
        match self.shows_layers {
            true => self.layer_tree.show(ui, theme, editor),
            false => self.slide_list.show(ui, theme, editor, &mut self.previews),
        }
    }

    fn file_menu(&mut self, ui: &mut Ui) {
        let items = [
            Command::ShowLibrary,
            Command::NewFile,
            Command::NewBoard,
            Command::NewDeck,
            Command::OpenFile,
            Command::Save,
            Command::SaveAs,
        ];
        let items = items.map(|command| menus::item(&self.editor, command));
        if let Some(command) = menu_button(ui, &self.theme, "File", &self.file.name(), &items) {
            self.run(ui.ctx(), command);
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

    fn canvas(&mut self, ui: &mut Ui, keys_are_taken: bool, escape_is_taken: bool) {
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
            let at = canvas_point(ui, at);
            self.editor.place_component(component, Some(at));
        }
        let ready = match self.editor.is_dev_mode() {
            true => self.editor.ready_frames().to_vec(),
            false => vec![],
        };
        let names = frame_names::layout(ui, &self.theme, &self.editor, &ready);
        let response = self.read_pointer(ui, &names, escape_is_taken);
        let pointer = response
            .hover_pos()
            .map(|pointer| canvas_point(ui, pointer));
        self.canvas_menu(ui, &response, pointer);
        let scene = self.shown_scene();
        if self.is(DocumentKind::Board) && !self.editor.shows_outlines() {
            board::dots(ui, &self.theme, self.editor.view);
        }
        self.canvas.show(ui, &scene, self.editor.view.to_affine());
        frame_names::show(ui, &names);
        overlay::show(ui, &self.theme, &self.editor, pointer);
        overlay::highlight(ui, &self.theme, &self.editor, self.agents.changed(ui.ctx()));
        if self.editor.is_dev_mode()
            && let Some(layer) = handoff::signs(ui, &self.theme, &self.editor)
        {
            self.editor.select(layer);
        }
        let is_on_name = |at| frame_names::at(&names, at).is_some();
        let is_busy = self.editor.is_dragging();
        if let Some(at) = response.interact_pointer_pos().or(response.hover_pos())
            && self.editor.rotates_at(canvas_point(ui, at))
            && (is_busy || !is_on_name(at))
            && !ui.input(|input| input.key_down(Key::Space))
        {
            let angle = self.editor.shown_angle();
            overlay::turning_pointer(ui, &self.theme, at, angle);
        }
        self.canvas_edit = grid_handles::show(ui, &self.theme, &self.editor);
        rulers::show(ui, &self.theme, &self.editor);
        typing::show(ui, &self.theme, &self.editor);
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

    fn read_keys(&mut self, ui: &Ui) {
        for event in shortcuts::clipboard_events(ui) {
            match event {
                Event::Copy => self.run(ui.ctx(), Command::Copy),
                Event::Cut => self.run(ui.ctx(), Command::Cut),
                Event::PasteImage(image) => self.importer.read_pixels(ui.ctx(), &image),
                Event::Paste(text) => {
                    let place = std::mem::take(&mut self.paste_place);
                    self.editor.paste(&text, place);
                }
                _ => {}
            }
        }
        for command in shortcuts::pressed(ui) {
            self.run(ui.ctx(), command);
        }
        let distance = shortcuts::nudge(ui, [self.settings.step, self.settings.large_step]);
        if distance != Vec2::ZERO {
            self.editor.nudge(distance);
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
            let position = position.map(|at| canvas_point(ui, at));
            if !imported.documents.is_empty() {
                self.editor.place(imported.documents, position);
            }
            if !imported.errors.is_empty() {
                self.message = Some(Message::new(imported.errors.join("\n")));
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

    fn toolbar(&mut self, ui: &mut Ui) {
        let shape = SHAPES
            .iter()
            .position(|(_, tool, _)| *tool == self.editor.tool);
        self.last_shape = shape.unwrap_or(self.last_shape);
        let left = [
            match self.editor.tool {
                Tool::Scale => (Command::ScaleTool, Tool::Scale, Icon::Scaling),
                _ => (Command::MoveTool, Tool::Move, Icon::MousePointer2),
            },
            (Command::FrameTool, Tool::Frame, Icon::Frame),
            SHAPES[self.last_shape],
        ];
        // Between both parts is the arrow that opens the menu with the shapes.
        let right = [
            (Command::PenTool, Tool::Pen, Icon::PenTool),
            match self.editor.tool {
                Tool::Bucket => (Command::BucketTool, Tool::Bucket, Icon::PaintBucket),
                _ => (Command::PencilTool, Tool::Pencil, Icon::Pencil),
            },
            (Command::TextTool, Tool::Text, Icon::Type),
        ];
        // Only there while it is of use, because the toolbar has little room.
        let can_combine = self.editor.is_enabled(Command::Union);
        let is_dev_mode = self.editor.is_dev_mode();
        let has_dev_mode = self.is(DocumentKind::Design);
        let extra = usize::from(can_combine) + usize::from(has_dev_mode);
        let buttons = left.len() + right.len() + extra;
        let (buttons, arrow) = match is_dev_mode {
            true => (1, 0.0),
            false => (buttons, ARROW_WIDTH),
        };
        let width = buttons as f32 * (height::TOOLBAR_CONTROL + space::XS) + space::XS + arrow;
        self.toolbar_area(ui, width).scope(|ui| {
            if is_dev_mode {
                return self.dev_mode_button(ui);
            }
            for tool in left {
                self.tool(ui, tool);
            }
            ui.spacing_mut().item_spacing.x = 0.0;
            let shapes = SHAPES.map(|(command, ..)| menus::item(&self.editor, command));
            self.tool_menu(ui, "Shapes", &shapes);
            ui.spacing_mut().item_spacing.x = space::XS;
            for tool in right {
                self.tool(ui, tool);
            }
            if can_combine {
                let items = menus::SHAPES.map(|command| menus::item(&self.editor, command));
                let control = vec2(height::TOOLBAR_CONTROL, height::TOOLBAR_CONTROL);
                let (icon, size) = (Icon::SquaresUnite, control);
                let command = icon_menu(ui, &self.theme, icon, "Combine shapes", size, &items);
                if let Some(command) = command {
                    self.run(ui.ctx(), command);
                }
            }
            if has_dev_mode {
                self.dev_mode_button(ui);
            }
        });
    }

    fn board_toolbar(&mut self, ui: &mut Ui) {
        let menus = board::TOOLS.iter().filter(|group| group.len() > 1).count();
        let width = board::TOOLS.len() as f32 * (height::TOOLBAR_CONTROL + space::XS)
            + menus as f32 * ARROW_WIDTH
            + space::XS;
        self.toolbar_area(ui, width).scope(|ui| {
            for (index, group) in board::TOOLS.iter().enumerate() {
                let used = group
                    .iter()
                    .position(|(_, tool, _)| *tool == self.editor.tool);
                let last = &mut self.last_tools[index];
                *last = used.unwrap_or(*last);
                let tool = group[*last];
                if group.len() == 1 {
                    self.tool(ui, tool);
                    continue;
                }
                ui.push_id(index, |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.tool(ui, tool);
                    let items = group.iter();
                    let items = items.map(|(command, ..)| menus::item(&self.editor, *command));
                    let name = format!("More tools like {}", tool.0.info().name);
                    self.tool_menu(ui, &name, &items.collect::<Vec<_>>());
                });
            }
        });
    }

    /// The arrow beside a tool, which opens others of its kind.
    fn tool_menu(&mut self, ui: &mut Ui, name: &str, items: &[MenuItem<Command>]) {
        let size = vec2(ARROW_WIDTH, height::TOOLBAR_CONTROL);
        let command = icon_menu(ui, &self.theme, Icon::ChevronDown, name, size, items);
        if let Some(command) = command {
            self.run(ui.ctx(), command);
        }
    }

    /// An empty bar at the bottom of the canvas, for buttons beside each other.
    fn toolbar_area(&self, ui: &mut Ui, width: f32) -> Ui {
        let size = vec2(width, height::TOOLBAR_CONTROL + 2.0 * space::XS);
        let center = ui.max_rect().center_bottom() - vec2(0.0, space::L + size.y / 2.0);
        let rect = Rect::from_center_size(center, size);
        self.floating(ui, rect);
        let inside = UiBuilder::new()
            .max_rect(rect.shrink(space::XS))
            .layout(Layout::left_to_right(Align::Center));
        let mut ui = ui.new_child(inside);
        // The free space between two buttons must not start a gesture on the canvas.
        ui.interact(rect, ui.scope_id().with("toolbar"), Sense::DRAG);
        ui.spacing_mut().item_spacing.x = space::XS;
        ui
    }

    fn is(&self, kind: DocumentKind) -> bool {
        self.editor.document().kind() == kind
    }

    fn dev_mode_button(&mut self, ui: &mut Ui) {
        let info = Command::DevMode.info();
        let (icon, shortcut) = (Icon::CodeXml, Some(info.shortcut()));
        let is_on = self.editor.is_dev_mode();
        if tool_button(ui, &self.theme, icon, info.name, shortcut, is_on).clicked() {
            self.run(ui.ctx(), Command::DevMode);
        }
    }

    fn tool(&mut self, ui: &mut Ui, (command, tool, icon): (Command, Tool, Icon)) {
        let info = command.info();
        let shortcut = Some(info.shortcut()).filter(|text| !text.is_empty());
        let selected = self.editor.tool == tool;
        if tool_button(ui, &self.theme, icon, info.name, shortcut, selected).clicked() {
            self.run(ui.ctx(), command);
        }
    }

    fn inspector(&mut self, ui: &mut Ui) {
        let zoom = [
            Command::ZoomActual,
            Command::ZoomFit,
            Command::ZoomSelection,
        ];
        let items = zoom.map(|command| menus::item(&self.editor, command));
        let label = format!("{:.0}%", self.editor.view.zoom() * 100.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if let Some(command) = menu_button(ui, &self.theme, "Zoom", &label, &items) {
                self.run(ui.ctx(), command);
            }
            if !Command::Present.works_on(self.editor.document().kind()) {
                return;
            }
            let info = Command::Present.info();
            let shortcut = Some(info.shortcut());
            if icon_button(ui, &self.theme, Icon::Play, info.name, shortcut, false).clicked() {
                self.run(ui.ctx(), Command::Present);
            }
        });
        if self.editor.is_dev_mode() {
            let files = self.dev_panel.show(ui, &self.theme, &mut self.editor);
            if let Some(files) = files {
                self.exporter.start(files);
            }
            return;
        }
        let mut tab = Some(self.editor.is_prototyping);
        let tabs = [(false, "Design"), (true, "Prototype")];
        if self.is(DocumentKind::Design) && segmented_control(ui, &self.theme, &mut tab, &tabs) {
            self.editor.is_prototyping = tab.unwrap_or_default();
        }
        if self.editor.tool == Tool::Frame && self.is(DocumentKind::Design) {
            self.frame_presets(ui);
            return;
        }
        let requests = inspector::show(ui, &self.theme, &self.editor, &mut self.previews);
        self.editor.edit(requests.edit.or(self.canvas_edit.take()));
        if let Some(files) = requests.export {
            self.exporter.start(files);
        }
        match requests.instance {
            Some(instance::Request::Swap(component)) => self.editor.swap_component(component),
            Some(instance::Request::Variant(edit)) => self.editor.edit_variants(edit),
            Some(instance::Request::Property(edit)) => self.editor.edit_properties(edit),
            Some(instance::Request::Reset(change)) => self.editor.reset_change(&change),
            Some(instance::Request::Run(command)) => self.run(ui.ctx(), command),
            None => {}
        }
        match requests.style {
            Some(styles::Request::Create(kind, name)) => self.editor.create_style(kind, &name),
            Some(styles::Request::Rename(style, name)) => self.editor.rename_style(style, &name),
            Some(styles::Request::Delete(style)) => {
                self.deleting = Deleting::start(&mut self.editor, Deletion::Style(style));
            }
            None => {}
        }
        if let Some(smoothness) = requests.smoothness {
            self.editor.smoothness = smoothness;
        }
        if let Some(ink) = requests.ink {
            self.editor.set_ink(ink);
        }
        if requests.stamp.is_some() {
            self.editor.stamp = requests.stamp;
        }
        if let Some(color) = requests.color {
            self.editor.select_color(color);
        }
        if let Some(stop) = requests.stop {
            self.editor.choose_stop(stop);
        }
        if let Some(command) = requests.command {
            self.run(ui.ctx(), command);
        }
    }

    fn frame_presets(&mut self, ui: &mut Ui) {
        ui.add_space(space::S);
        for (name, width, height) in FRAME_PRESETS {
            let label = format!("{name}, {width} × {height}");
            if button(ui, &self.theme, &label, ButtonKind::Secondary).clicked() {
                self.editor.add_frame(name, Size::new(width, height));
            }
        }
    }

    fn canvas_menu(&mut self, ui: &Ui, response: &Response, pointer: Option<Point>) {
        let is_clicked = ui.input(|input| input.pointer.secondary_clicked());
        let is_clicked = is_clicked && !self.editor.is_dragging();
        let pointer = pointer.filter(|_| is_clicked);
        if let Some(pointer) = pointer {
            self.editor.select_at(pointer);
        }
        let commands = match self.editor.selection().is_empty() {
            true => menus::CANVAS,
            false => menus::LAYERS,
        };
        let sections = menus::sections(&self.editor, commands);
        if let Some(command) = context_menu(ui, &self.theme, response, pointer.is_some(), &sections)
        {
            self.run(ui.ctx(), command);
        }
    }

    fn read_pointer(&mut self, ui: &Ui, names: &[FrameName], escape_is_taken: bool) -> Response {
        // DRAG alone, so that Tab does not stop at the canvas.
        let response = ui.interact(ui.max_rect(), ui.scope_id().with("canvas"), Sense::DRAG);
        self.navigate(ui, &response);
        let (space_down, escape, modifiers) = ui.input(|input| {
            let modifiers = Modifiers {
                shift: input.modifiers.shift,
                alt: input.modifiers.alt,
                ctrl: input.modifiers.ctrl,
            };
            let escape = input.key_pressed(Key::Escape);
            (input.key_down(Key::Space), escape, modifiers)
        });
        let is_blocked = shortcuts::are_blocked(ui) && !typing::has_focus(ui);
        if escape && !escape_is_taken && !is_blocked {
            self.editor.cancel();
        }
        if let Some(pointer) = response.hover_pos()
            && self.editor.is_in_text(canvas_point(ui, pointer))
        {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        if let Some(pointer) = response.hover_pos()
            && let Some(direction) = self.editor.resize_direction(canvas_point(ui, pointer))
        {
            ui.ctx().set_cursor_icon(resize_cursor(direction));
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            // The window can lose the pointer without a release, for example to a dialog.
            if self.editor.is_dragging() {
                self.editor.cancel();
            }
            if response.hovered() && !self.editor.tool.selects() && !space_down {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            return response;
        };
        let name = frame_names::at(names, pointer).filter(|_| {
            self.editor.tool.selects() && !self.editor.is_on_ruler(canvas_point(ui, pointer))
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
        let pointer = canvas_point(ui, pointer);
        if response.drag_started_by(PointerButton::Primary) && !space_down {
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
            self.editor.pointer_up();
        }
        if double_click && name.is_none() && !space_down {
            self.editor.double_click(pointer);
        }
        if ui.input(|input| input.pointer.button_triple_clicked(PointerButton::Primary)) {
            self.editor.triple_click();
        }
        response
    }

    /// Pans with the scroll wheel, the middle mouse button, or Space and dragging.
    /// Zooms with Ctrl and the scroll wheel, or by pinching on a touchpad.
    fn navigate(&mut self, ui: &Ui, response: &Response) {
        let space_down = ui.input(|input| input.key_down(Key::Space));
        let mut distance = eframe::egui::Vec2::ZERO;
        if response.dragged_by(PointerButton::Middle)
            || (space_down && response.dragged_by(PointerButton::Primary))
        {
            distance += response.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if space_down && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if response.hovered() {
            distance += ui.input(|input| input.smooth_scroll_delta());
        }
        let view = &mut self.editor.view;
        *view = view.pan_by(Vec2::new(distance.x.into(), distance.y.into()));

        if let Some(pointer) = response.hover_pos() {
            let factor = ui.input(|input| input.zoom_delta());
            *view = view.zoom_at(canvas_point(ui, pointer), factor.into());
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

    fn floating(&self, ui: &Ui, rect: Rect) {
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

/// The editor counts from the top left corner of the canvas.
fn canvas_point(ui: &Ui, pointer: Pos2) -> Point {
    let point = pointer - ui.max_rect().min;
    Point::new(point.x.into(), point.y.into())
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

impl eframe::App for EditorApp {
    // Before each frame, and also while the window is minimized.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.agents.update(ctx, &mut self.settings);
        let editor = &self.editor;
        self.present.take_if(|present| !present.show(ctx, editor));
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
        if !self.hides_interface {
            Panel::right("inspector")
                .default_size(PANEL_WIDTH)
                .size_range(PANEL_WIDTHS)
                .frame(panel)
                .show(ui, |ui| {
                    self.inspector(ui);
                    ui.take_available_space();
                });
        }
        if let Some(open) = self.left_panel.filter(|_| !self.hides_interface) {
            Panel::left("left_panel")
                .default_size(PANEL_WIDTH)
                .size_range(PANEL_WIDTHS)
                .frame(panel)
                .show(ui, |ui| {
                    self.file_menu(ui);
                    // A section brings its own line.
                    if open != LeftPanel::Tools {
                        ui.separator();
                    }
                    match open {
                        LeftPanel::Assets => return self.assets(ui),
                        LeftPanel::Tools => {
                            return self.tools.show(ui, &self.theme, &mut self.editor);
                        }
                        LeftPanel::File => {}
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
                .resizable(true)
                .frame(panel)
                .show(ui, |ui| {
                    slide_list::notes(ui, &self.theme, &mut self.editor)
                });
        }
        let page = self.editor.shown().page(self.editor.page());
        let mut background = self.theme.canvas_background;
        if let Some(page) = page
            && !self.editor.shows_outlines()
        {
            background = background.blend(overlay::color32(page.background));
        }
        CentralPanel::no_frame()
            .frame(Frame::new().fill(background))
            .show(ui, |ui| self.canvas(ui, keys_are_taken, escape_is_taken));
        self.palette(ui.ctx());
        self.handle_files(ui.ctx(), frame);
    }

    // Not called after a crash, so the recovery copy stays.
    fn on_exit(&mut self) {
        self.saver.finish();
        if let Some(recovery) = self.recovery.take() {
            recovery.remove();
        }
    }
}
