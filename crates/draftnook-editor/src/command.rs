//! All commands with their names and shortcuts, when they are possible, and what they do.

use std::collections::HashSet;

use draftnook_doc::{
    BooleanOperation, Document, DocumentKind, History, Node, NodeId, NodeKind, Op, Parent,
};
use draftnook_scene::SceneItem;

use crate::editor::is_reachable;
use crate::layout::arrange::{Order, in_page_order};
use crate::{Editor, Tool};

/// How much one press of a key zooms.
const ZOOM_STEP: f64 = 2.0;

/// Everything that can be started with a shortcut or from a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Palette,
    Variables,
    PublishLibrary,
    Libraries,
    ExportVariables,
    ImportVariables,
    /// Plays the prototype.
    Present,
    DevMode,
    NewFile,
    NewBoard,
    NewDeck,
    ShowLibrary,
    NewWindow,
    Settings,
    ToggleTheme,
    OpenFile,
    Save,
    SaveAs,
    PlaceImage,
    Export,
    ExportPdf,
    ExportSlides,
    ExportSlide,
    Undo,
    Redo,
    Cut,
    Copy,
    CopyAsPng,
    CopyAsSvg,
    CopyAsCss,
    Paste,
    PasteInPlace,
    PasteOver,
    Duplicate,
    CopyProperties,
    PasteProperties,
    Delete,
    Group,
    WrapInFrame,
    Union,
    Subtract,
    Intersect,
    Exclude,
    ToggleMask,
    Flatten,
    Simplify,
    OutlineStrokes,
    ConvertText,
    AddAutoLayout,
    RemoveAutoLayout,
    CreateComponent,
    CombineVariants,
    GoToComponent,
    ResetInstance,
    DetachInstance,
    RestoreComponent,
    Ungroup,
    FillWithPattern,
    BringToFront,
    BringForward,
    SendBackward,
    SendToBack,
    AlignLeft,
    AlignCenters,
    AlignRight,
    AlignTop,
    AlignMiddles,
    AlignBottom,
    DistributeHorizontally,
    DistributeVertically,
    TidyUp,
    AddPage,
    AddSlide,
    DuplicatePage,
    RenamePage,
    DeletePage,
    FlipHorizontal,
    FlipVertical,
    Rename,
    ToggleVisible,
    ToggleLocked,
    SelectAll,
    SelectNext,
    SelectPrevious,
    SelectChildren,
    JoinPoints,
    SelectParent,
    Find,
    Shortcuts,
    SelectSameFill,
    SelectSameStroke,
    SelectSameStyle,
    SelectSameComponent,
    ZoomIn,
    ZoomOut,
    ZoomActual,
    ZoomFit,
    ZoomSelection,
    ToggleGuides,
    ToggleRulers,
    TogglePixels,
    ToggleOutlines,
    ToggleInterface,
    PickColor,
    MoveTool,
    ScaleTool,
    FrameTool,
    SectionTool,
    PenTool,
    PencilTool,
    BucketTool,
    RectangleTool,
    EllipseTool,
    LineTool,
    ArrowTool,
    TextTool,
    PolygonTool,
    StickyTool,
    RoundedTool,
    DiamondTool,
    ConnectorTool,
    MarkerTool,
    HighlighterTool,
    EraserTool,
    StampTool,
    TableTool,
    CodeTool,
    // These work while someone types into a cell.
    AddRow,
    AddColumn,
    MoveRowUp,
    MoveRowDown,
    MoveColumnLeft,
    MoveColumnRight,
    RemoveRow,
    RemoveColumn,
    StarTool,
}

pub struct CommandInfo {
    pub command: Command,
    pub name: &'static str,
    /// The first one is shown in menus. The last part is the name of a key.
    pub shortcuts: &'static [&'static str],
}

/// The only place where names and shortcuts are written down.
pub const COMMANDS: &[CommandInfo] = &[
    info(Command::Palette, "Actions", &["Ctrl+K"]),
    info(Command::NewFile, "New design", &["Ctrl+N"]),
    info(Command::NewBoard, "New board", &[]),
    info(Command::NewDeck, "New deck", &[]),
    info(Command::OpenFile, "Open…", &["Ctrl+O"]),
    info(Command::ShowLibrary, "Back to library", &[]),
    info(Command::NewWindow, "New window", &["Ctrl+Shift+N"]),
    info(Command::Settings, "Settings…", &["Ctrl+,"]),
    info(Command::ToggleTheme, "Toggle dark and light theme", &[]),
    info(Command::Shortcuts, "Keyboard shortcuts", &["F1"]),
    info(Command::Save, "Save", &["Ctrl+S"]),
    info(Command::SaveAs, "Save as…", &["Ctrl+Shift+S"]),
    info(
        Command::PlaceImage,
        "Place image or SVG…",
        &["Ctrl+Shift+K"],
    ),
    info(Command::Export, "Export…", &["Ctrl+Shift+E"]),
    info(Command::ExportPdf, "Export frames as PDF…", &[]),
    info(Command::ExportSlides, "Export slides as PDF…", &[]),
    info(Command::ExportSlide, "Export this slide as PDF…", &[]),
    info(Command::Variables, "Variables", &[]),
    info(Command::PublishLibrary, "Publish as library…", &[]),
    info(Command::Libraries, "Libraries…", &[]),
    info(Command::ExportVariables, "Export variables…", &[]),
    info(Command::ImportVariables, "Import variables…", &[]),
    info(Command::Present, "Present", &["Ctrl+Alt+Enter", "F5"]),
    info(Command::DevMode, "Dev mode", &["Shift+D"]),
    info(Command::Undo, "Undo", &["Ctrl+Z"]),
    info(Command::Redo, "Redo", &["Ctrl+Shift+Z", "Ctrl+Y"]),
    info(Command::Cut, "Cut", &["Ctrl+X"]),
    info(Command::Copy, "Copy", &["Ctrl+C"]),
    info(Command::CopyAsPng, "Copy as PNG", &["Ctrl+Shift+C"]),
    info(Command::CopyAsSvg, "Copy as SVG", &[]),
    info(Command::CopyAsCss, "Copy as CSS", &[]),
    info(Command::Paste, "Paste", &["Ctrl+V"]),
    info(
        Command::PasteInPlace,
        "Paste in the same place",
        &["Ctrl+Shift+V"],
    ),
    info(Command::PasteOver, "Paste over selection", &[]),
    info(Command::Duplicate, "Duplicate", &["Ctrl+D"]),
    info(Command::CopyProperties, "Copy properties", &["Ctrl+Alt+C"]),
    info(
        Command::PasteProperties,
        "Paste properties",
        &["Ctrl+Alt+V"],
    ),
    info(Command::Delete, "Delete", &["Delete", "Backspace"]),
    info(Command::Group, "Group", &["Ctrl+G"]),
    info(Command::WrapInFrame, "Wrap in frame", &["Ctrl+Alt+G"]),
    info(Command::Union, "Union", &["Alt+Shift+U"]),
    info(Command::Subtract, "Subtract", &["Alt+Shift+S"]),
    info(Command::Intersect, "Intersect", &["Alt+Shift+I"]),
    info(Command::Exclude, "Exclude", &["Alt+Shift+E"]),
    info(Command::ToggleMask, "Use as mask", &["Ctrl+Alt+M"]),
    info(Command::Flatten, "Flatten", &["Ctrl+E"]),
    info(Command::Simplify, "Simplify path", &[]),
    info(Command::OutlineStrokes, "Outline strokes", &["Ctrl+Alt+O"]),
    info(Command::ConvertText, "Convert text to paths", &[]),
    info(Command::AddAutoLayout, "Add auto layout", &["Shift+A"]),
    info(
        Command::RemoveAutoLayout,
        "Remove auto layout",
        &["Alt+Shift+A"],
    ),
    info(
        Command::CreateComponent,
        "Create component",
        &["Ctrl+Alt+K"],
    ),
    info(Command::CombineVariants, "Combine as variants", &[]),
    info(Command::GoToComponent, "Go to main component", &[]),
    info(Command::ResetInstance, "Reset all changes", &[]),
    info(Command::DetachInstance, "Detach instance", &["Ctrl+Alt+B"]),
    info(Command::RestoreComponent, "Restore component", &[]),
    info(Command::Ungroup, "Ungroup", &["Ctrl+Shift+G"]),
    info(
        Command::FillWithPattern,
        "Fill back layer with front layer",
        &[],
    ),
    // On many keyboards, the brackets need AltGr. So the arrows come first.
    info(
        Command::BringToFront,
        "Bring to front",
        &["Ctrl+Shift+Up", "]"],
    ),
    info(
        Command::BringForward,
        "Bring forward",
        &["Ctrl+Alt+Up", "Ctrl+]"],
    ),
    info(
        Command::SendBackward,
        "Send backward",
        &["Ctrl+Alt+Down", "Ctrl+["],
    ),
    info(
        Command::SendToBack,
        "Send to back",
        &["Ctrl+Shift+Down", "["],
    ),
    info(Command::AlignLeft, "Align left", &["Alt+A"]),
    info(
        Command::AlignCenters,
        "Align horizontal centers",
        &["Alt+H"],
    ),
    info(Command::AlignRight, "Align right", &["Alt+D"]),
    info(Command::AlignTop, "Align top", &["Alt+W"]),
    info(Command::AlignMiddles, "Align vertical centers", &["Alt+V"]),
    info(Command::AlignBottom, "Align bottom", &["Alt+S"]),
    info(
        Command::DistributeHorizontally,
        "Distribute horizontally",
        &["Alt+Shift+H"],
    ),
    info(
        Command::DistributeVertically,
        "Distribute vertically",
        &["Alt+Shift+V"],
    ),
    info(Command::TidyUp, "Tidy up", &["Ctrl+Alt+T"]),
    info(Command::FlipHorizontal, "Flip horizontally", &["Shift+H"]),
    info(Command::FlipVertical, "Flip vertically", &["Shift+V"]),
    info(Command::AddSlide, "New slide", &["Ctrl+M"]),
    info(Command::AddPage, "Add page", &[]),
    info(Command::DuplicatePage, "Duplicate page", &[]),
    info(Command::RenamePage, "Rename page", &[]),
    info(Command::DeletePage, "Delete page", &[]),
    info(Command::Rename, "Rename", &["Ctrl+R"]),
    info(Command::Find, "Find and replace", &["Ctrl+F"]),
    info(Command::ToggleVisible, "Show or hide", &["Ctrl+Shift+H"]),
    info(Command::ToggleLocked, "Lock or unlock", &["Ctrl+Shift+L"]),
    info(Command::SelectAll, "Select all", &["Ctrl+A"]),
    info(Command::SelectNext, "Select next layer", &["N"]),
    info(
        Command::SelectPrevious,
        "Select previous layer",
        &["Shift+N"],
    ),
    info(Command::SelectChildren, "Select children", &["Enter"]),
    info(Command::JoinPoints, "Join points", &["Ctrl+J"]),
    info(Command::SelectParent, "Select parent", &["Shift+Enter"]),
    info(
        Command::SelectSameFill,
        "Select layers with the same fill",
        &[],
    ),
    info(
        Command::SelectSameStroke,
        "Select layers with the same stroke",
        &[],
    ),
    info(
        Command::SelectSameStyle,
        "Select layers with the same style",
        &[],
    ),
    info(
        Command::SelectSameComponent,
        "Select layers of the same component",
        &[],
    ),
    // On some keyboards, + needs Shift, but = lies on the same key.
    info(Command::ZoomIn, "Zoom in", &["Ctrl+Plus", "Ctrl+Equals"]),
    info(Command::ZoomOut, "Zoom out", &["Ctrl+Minus"]),
    info(Command::ZoomActual, "Zoom to 100%", &["Ctrl+0"]),
    info(Command::ZoomFit, "Fit all", &["Shift+1"]),
    info(Command::ZoomSelection, "Zoom to selection", &["Shift+2"]),
    info(Command::ToggleGuides, "Toggle layout guides", &["Shift+G"]),
    info(Command::ToggleRulers, "Toggle rulers", &["Shift+R"]),
    info(Command::TogglePixels, "Toggle snapping to pixels", &[]),
    info(
        Command::ToggleOutlines,
        "Toggle outline view",
        &["Ctrl+Shift+3"],
    ),
    // On a German keyboard, the backslash needs AltGr.
    info(
        Command::ToggleInterface,
        "Show or hide the interface",
        &["Ctrl+.", "Ctrl+\\"],
    ),
    info(Command::PickColor, "Pick color", &["I"]),
    info(Command::MoveTool, "Move", &["V"]),
    info(Command::ScaleTool, "Scale", &["K"]),
    info(Command::FrameTool, "Frame", &["F"]),
    info(Command::SectionTool, "Section", &["Shift+S"]),
    info(Command::PenTool, "Pen", &["P"]),
    info(Command::PencilTool, "Pencil", &["Shift+P"]),
    info(Command::BucketTool, "Paint bucket", &["B"]),
    info(Command::RectangleTool, "Rectangle", &["R"]),
    info(Command::EllipseTool, "Ellipse", &["O"]),
    info(Command::LineTool, "Line", &["L"]),
    info(Command::ArrowTool, "Arrow", &["Shift+L"]),
    info(Command::TextTool, "Text", &["T"]),
    info(Command::PolygonTool, "Polygon", &[]),
    info(Command::StickyTool, "Sticky note", &["S"]),
    info(Command::RoundedTool, "Rounded rectangle", &[]),
    info(Command::DiamondTool, "Diamond", &[]),
    info(Command::ConnectorTool, "Connector", &["X"]),
    info(Command::MarkerTool, "Marker", &["M"]),
    info(Command::HighlighterTool, "Highlighter", &["Shift+M"]),
    info(Command::EraserTool, "Eraser", &["Shift+E"]),
    info(Command::StampTool, "Stamp", &["E"]),
    info(Command::TableTool, "Table", &["Shift+T"]),
    info(Command::CodeTool, "Code", &["C"]),
    info(Command::AddRow, "Add row", &[]),
    info(Command::AddColumn, "Add column", &[]),
    info(Command::MoveRowUp, "Move row up", &[]),
    info(Command::MoveRowDown, "Move row down", &[]),
    info(Command::MoveColumnLeft, "Move column left", &[]),
    info(Command::MoveColumnRight, "Move column right", &[]),
    info(Command::RemoveRow, "Remove row", &[]),
    info(Command::RemoveColumn, "Remove column", &[]),
    info(Command::StarTool, "Star", &[]),
];

const fn info(
    command: Command,
    name: &'static str,
    shortcuts: &'static [&'static str],
) -> CommandInfo {
    CommandInfo {
        command,
        name,
        shortcuts,
    }
}

impl CommandInfo {
    /// The shortcut to show, or an empty text.
    pub fn shortcut(&self) -> &'static str {
        self.shortcuts.first().copied().unwrap_or_default()
    }
}

impl Command {
    pub fn info(self) -> &'static CommandInfo {
        // A test makes sure that every command is in the table.
        let found = COMMANDS.iter().find(|info| info.command == self);
        found.unwrap_or(&COMMANDS[0])
    }

    /// Whether it exists in this kind of document. Menus leave out all others.
    pub fn works_on(self, kind: DocumentKind) -> bool {
        let is_for_design = matches!(
            self,
            Self::Variables
                | Self::PublishLibrary
                | Self::Libraries
                | Self::ExportVariables
                | Self::ImportVariables
                | Self::Find
                | Self::Present
                | Self::DevMode
                | Self::ExportPdf
                | Self::CopyAsCss
                | Self::WrapInFrame
                | Self::Union
                | Self::Subtract
                | Self::Intersect
                | Self::Exclude
                | Self::ToggleMask
                | Self::Flatten
                | Self::OutlineStrokes
                | Self::ConvertText
                | Self::JoinPoints
                | Self::AddAutoLayout
                | Self::RemoveAutoLayout
                | Self::CreateComponent
                | Self::CombineVariants
                | Self::GoToComponent
                | Self::ResetInstance
                | Self::DetachInstance
                | Self::RestoreComponent
                | Self::FillWithPattern
                | Self::SelectSameStyle
                | Self::SelectSameComponent
                | Self::ScaleTool
                | Self::FrameTool
                | Self::PenTool
                | Self::PencilTool
                | Self::BucketTool
                | Self::LineTool
                | Self::ArrowTool
                | Self::StarTool
        );
        let is_for_board = matches!(
            self,
            Self::StickyTool
                | Self::RoundedTool
                | Self::DiamondTool
                | Self::ConnectorTool
                | Self::MarkerTool
                | Self::HighlighterTool
                | Self::EraserTool
                | Self::StampTool
                | Self::TableTool
                | Self::CodeTool
        );
        let is_for_board = is_for_board || self.table_edit().is_some();
        // A deck has one page, and nobody builds an app from it.
        let is_not_for_deck = matches!(
            self,
            Self::AddPage
                | Self::DuplicatePage
                | Self::DeletePage
                | Self::RenamePage
                | Self::DevMode
                | Self::CopyAsCss
                | Self::ExportPdf
        );
        let is_for_deck = matches!(
            self,
            Self::AddSlide | Self::ExportSlides | Self::ExportSlide
        );
        match kind {
            DocumentKind::Design => !is_for_board && !is_for_deck,
            DocumentKind::Board => !is_for_design && !is_for_deck,
            DocumentKind::Deck => !is_for_board && !is_not_for_deck,
        }
    }

    /// Whether it changes more than the look of the selected layers.
    fn changes_structure(self) -> bool {
        matches!(
            self,
            Self::Cut
                | Self::Duplicate
                | Self::Group
                | Self::WrapInFrame
                | Self::Union
                | Self::Subtract
                | Self::Intersect
                | Self::Exclude
                | Self::ToggleMask
                | Self::Flatten
                | Self::OutlineStrokes
                | Self::ConvertText
                | Self::AddAutoLayout
                | Self::RemoveAutoLayout
                | Self::CreateComponent
                | Self::CombineVariants
                | Self::DetachInstance
                | Self::Ungroup
                | Self::FillWithPattern
                | Self::BringToFront
                | Self::BringForward
                | Self::SendBackward
                | Self::SendToBack
                | Self::AlignLeft
                | Self::AlignCenters
                | Self::AlignRight
                | Self::AlignTop
                | Self::AlignMiddles
                | Self::AlignBottom
                | Self::DistributeHorizontally
                | Self::DistributeVertically
                | Self::TidyUp
                | Self::FlipHorizontal
                | Self::FlipVertical
                | Self::Rename
                | Self::ToggleLocked
        )
    }
}

impl Editor {
    pub fn is_enabled(&self, command: Command) -> bool {
        match command {
            _ if !command.works_on(self.document.kind()) => false,
            _ if self.dev_mode && !command.works_in_dev_mode() => false,
            _ if command.changes_structure() && self.is_structure_fixed() => false,
            Command::Undo | Command::Redo if self.is_typing() => {
                self.can_undo_typing(command == Command::Redo)
            }
            Command::ExportVariables => {
                let mut collections = self.document.collections().iter();
                collections.any(|collection| !collection.variables.is_empty())
            }
            Command::Undo => self.history.can_undo() || self.pen.is_some(),
            Command::Redo => self.history.can_redo(),
            Command::Palette
            | Command::Variables
            | Command::PublishLibrary
            | Command::Libraries
            | Command::ImportVariables
            | Command::Find
            | Command::DevMode
            | Command::Present
            | Command::NewFile
            | Command::NewBoard
            | Command::NewDeck
            | Command::ShowLibrary
            | Command::NewWindow
            | Command::Settings
            | Command::ToggleTheme
            | Command::Shortcuts
            | Command::OpenFile
            | Command::Save
            | Command::SaveAs
            | Command::PlaceImage
            | Command::Export
            | Command::ExportPdf
            | Command::ExportSlides
            | Command::ExportSlide
            | Command::Paste
            | Command::PasteInPlace
            | Command::AddPage
            | Command::AddSlide
            | Command::DuplicatePage
            | Command::RenamePage
            | Command::ZoomIn
            | Command::ZoomOut
            | Command::ZoomActual
            | Command::ZoomFit
            | Command::ToggleGuides
            | Command::ToggleRulers
            | Command::TogglePixels
            | Command::ToggleOutlines
            | Command::ToggleInterface
            | Command::PickColor
            | Command::MoveTool
            | Command::ScaleTool
            | Command::FrameTool
            | Command::SectionTool
            | Command::PenTool
            | Command::PencilTool
            | Command::BucketTool
            | Command::RectangleTool
            | Command::EllipseTool
            | Command::LineTool
            | Command::ArrowTool
            | Command::TextTool
            | Command::PolygonTool
            | Command::StickyTool
            | Command::RoundedTool
            | Command::DiamondTool
            | Command::ConnectorTool
            | Command::MarkerTool
            | Command::HighlighterTool
            | Command::EraserTool
            | Command::StampTool
            | Command::TableTool
            | Command::CodeTool
            | Command::StarTool => true,
            // While someone edits a path, these would mean its points.
            Command::SelectAll | Command::SelectNext | Command::SelectPrevious => {
                self.path_edit.is_none() && !self.selectable().is_empty()
            }
            Command::SelectChildren if self.pen.is_some() => true,
            Command::SelectChildren if self.dev_mode => !self.selected_children().is_empty(),
            Command::SelectChildren => {
                let is_text = |node: &Node| !node.kind.texts().is_empty();
                self.selected_nodes().any(is_text)
                    || !self.selected_children().is_empty()
                    || matches!(self.selection[..], [id] if self.can_crop(id) || self.can_edit_path(id))
            }
            Command::FillWithPattern => self.pattern_pair().is_some(),
            Command::PasteProperties => self.copied_look.is_some() && !self.selection.is_empty(),
            Command::AlignLeft
            | Command::AlignCenters
            | Command::AlignRight
            | Command::AlignTop
            | Command::AlignMiddles
            | Command::AlignBottom => self.can_align(),
            Command::DistributeHorizontally | Command::DistributeVertically => {
                self.selection.len() > 2
            }
            Command::TidyUp => self.selection.len() > 1,
            Command::AddRow
            | Command::AddColumn
            | Command::MoveRowUp
            | Command::MoveRowDown
            | Command::MoveColumnLeft
            | Command::MoveColumnRight
            | Command::RemoveRow
            | Command::RemoveColumn => {
                let edit = command.table_edit();
                edit.is_some_and(|edit| self.edited_table(edit).is_some())
            }
            Command::DeletePage => self.document.pages().len() > 1,
            Command::Ungroup => self.can_ungroup(),
            Command::CreateComponent => self.can_create_component(),
            Command::CombineVariants => self.can_combine_variants(),
            Command::GoToComponent => {
                let component = self.selected_component();
                component.is_some_and(|id| !id.is_shared() && self.removed_layer(id).is_none())
            }
            Command::ResetInstance => {
                let mut ids = self.selection.iter();
                ids.any(|id| !self.changes(*id).is_empty())
            }
            Command::DetachInstance => {
                let mut ids = self.selection.iter();
                ids.any(|id| self.document.instance(*id).is_some())
            }
            Command::RestoreComponent => {
                let component = self.selected_component();
                component.is_some_and(|id| self.removed_layer(id).is_some())
            }
            Command::RemoveAutoLayout => {
                let mut ids = self.selection.iter();
                self.has_auto_layout() && ids.all(|id| self.document.instance(*id).is_none())
            }
            Command::JoinPoints => self.can_join_points(),
            Command::Flatten => self.can_flatten(),
            Command::Simplify => self.can_simplify(),
            Command::OutlineStrokes => self.has_strokes(),
            Command::ConvertText => self.has_only_texts(),
            Command::Union | Command::Subtract | Command::Intersect | Command::Exclude => {
                self.can_combine()
            }
            Command::SelectParent => !self.selected_parents().is_empty(),
            Command::SelectSameFill
            | Command::SelectSameStroke
            | Command::SelectSameStyle
            | Command::SelectSameComponent => !self.similar(command).is_empty(),
            Command::Delete if self.pen.is_some() => true,
            Command::Cut
            | Command::Copy
            | Command::CopyAsPng
            | Command::CopyAsSvg
            | Command::CopyAsCss
            | Command::PasteOver
            | Command::Duplicate
            | Command::CopyProperties
            | Command::Delete
            | Command::Group
            | Command::WrapInFrame
            | Command::AddAutoLayout
            | Command::BringToFront
            | Command::BringForward
            | Command::SendBackward
            | Command::SendToBack
            | Command::FlipHorizontal
            | Command::FlipVertical
            | Command::Rename
            | Command::ToggleMask
            | Command::ToggleVisible
            | Command::ToggleLocked
            | Command::ZoomSelection => !self.selection.is_empty(),
        }
    }

    /// Whether the command was only about the path that is being drawn. All commands that
    /// need a finished path get one.
    fn run_for_pen(&mut self, command: Command) -> bool {
        if self.pen.is_none() {
            return false;
        }
        match command {
            Command::Undo | Command::Delete => self.undo_pen(),
            Command::SelectChildren => self.finish_pen(false),
            Command::Redo | Command::PenTool => {}
            Command::ZoomIn
            | Command::ZoomOut
            | Command::ZoomActual
            | Command::ZoomFit
            | Command::ZoomSelection
            | Command::ToggleGuides
            | Command::ToggleRulers
            | Command::TogglePixels
            | Command::ToggleOutlines => return false,
            _ => {
                self.finish_pen(false);
                return false;
            }
        }
        true
    }

    /// Does nothing if the command is not possible at the moment.
    pub fn run(&mut self, command: Command) {
        // During a gesture, the document must not change under it.
        if self.is_dragging() || !self.is_enabled(command) {
            return;
        }
        if self.run_for_pen(command) {
            return;
        }
        // It needs to know the cell, so typing goes on.
        if let Some(edit) = command.table_edit() {
            return self.edit_table(edit);
        }
        match command {
            Command::Undo | Command::Redo if self.is_typing() => {
                self.undo_typing(command == Command::Redo);
                return;
            }
            Command::Save | Command::SaveAs => {}
            _ => self.finish_typing(),
        }
        match command {
            Command::Undo => {
                let old = self.selections.get(&self.position()).cloned();
                self.go_through_history(History::undo, old.unwrap_or_default());
            }
            Command::Redo => self.go_through_history(History::redo, vec![]),
            Command::DevMode => self.toggle_dev_mode(),
            Command::Duplicate => self.duplicate(),
            Command::CopyProperties => self.copy_properties(),
            Command::PasteProperties => self.paste_properties(),
            Command::Delete if self.delete_stop() => {}
            Command::Delete if self.path_edit.is_some() => self.delete_points(),
            Command::Cut | Command::Delete => {
                let ids = self.top_selection().into_iter();
                self.commit(ids.map(|node| Op::Remove { node }).collect());
            }
            Command::Group => self.wrap_selection(NodeKind::Group),
            Command::AddAutoLayout => self.add_auto_layout(),
            Command::RemoveAutoLayout => self.remove_auto_layout(),
            Command::CreateComponent => self.create_component(),
            Command::CombineVariants => self.combine_variants(),
            Command::GoToComponent => self.go_to_component(),
            Command::ResetInstance => self.reset_instances(),
            Command::DetachInstance => self.detach_instances(),
            Command::RestoreComponent => self.restore_component(),
            Command::WrapInFrame => self.wrap_selection(NodeKind::Frame { clip: false }),
            Command::Union => self.combine(BooleanOperation::Union),
            Command::Subtract => self.combine(BooleanOperation::Subtract),
            Command::Intersect => self.combine(BooleanOperation::Intersect),
            Command::Exclude => self.combine(BooleanOperation::Exclude),
            Command::ToggleMask => self.toggle_mask(),
            Command::Flatten => self.flatten(),
            Command::OutlineStrokes => self.outline_strokes(),
            Command::ConvertText => self.convert_texts(),
            Command::Ungroup => self.ungroup(),
            Command::FillWithPattern => self.fill_with_pattern(),
            Command::BringToFront => self.reorder(Order::Front),
            Command::BringForward => self.reorder(Order::Forward),
            Command::SendBackward => self.reorder(Order::Backward),
            Command::SendToBack => self.reorder(Order::Back),
            Command::AlignLeft
            | Command::AlignCenters
            | Command::AlignRight
            | Command::AlignTop
            | Command::AlignMiddles
            | Command::AlignBottom => self.align(command),
            Command::DistributeHorizontally => self.distribute(true),
            Command::DistributeVertically => self.distribute(false),
            Command::TidyUp => self.tidy_up(),
            Command::FlipHorizontal => self.commit(self.flip(true)),
            Command::FlipVertical => self.commit(self.flip(false)),
            Command::AddPage => self.add_page(),
            Command::AddSlide => self.add_slide(),
            Command::DuplicatePage => self.duplicate_page(self.page),
            Command::DeletePage => self.delete_page(self.page),
            // Handled above.
            Command::AddRow
            | Command::AddColumn
            | Command::MoveRowUp
            | Command::MoveRowDown
            | Command::MoveColumnLeft
            | Command::MoveColumnRight
            | Command::RemoveRow
            | Command::RemoveColumn => {}
            // The app handles files and the clipboard, shows the palette and picks colors.
            // For a new name, it opens a text field and then calls `Editor::rename`.
            Command::Palette
            | Command::Variables
            | Command::PublishLibrary
            | Command::Libraries
            | Command::ExportVariables
            | Command::ImportVariables
            | Command::Find
            | Command::NewFile
            | Command::NewBoard
            | Command::NewDeck
            | Command::ShowLibrary
            | Command::NewWindow
            | Command::Settings
            | Command::ToggleTheme
            | Command::Shortcuts
            | Command::OpenFile
            | Command::Save
            | Command::SaveAs
            | Command::PlaceImage
            | Command::Export
            | Command::ExportPdf
            | Command::ExportSlides
            | Command::ExportSlide
            | Command::Copy
            | Command::CopyAsPng
            | Command::CopyAsSvg
            | Command::CopyAsCss
            | Command::Paste
            | Command::PasteInPlace
            | Command::PasteOver
            | Command::Rename
            | Command::RenamePage
            | Command::Simplify
            | Command::ToggleInterface
            | Command::Present
            | Command::PickColor => {}
            Command::ToggleVisible => {
                let all_hidden = self.selected_nodes().all(|node| !node.visible);
                self.set_visible(&self.selection.clone(), all_hidden);
            }
            Command::ToggleLocked => {
                let all_locked = self.selected_nodes().all(|node| node.locked);
                self.set_locked(&self.selection.clone(), !all_locked);
            }
            Command::JoinPoints => self.join_points(),
            Command::SelectAll => self.selection = self.selectable(),
            Command::SelectNext => self.select_beside(false),
            Command::SelectPrevious => self.select_beside(true),
            Command::SelectChildren if self.dev_mode => self.selection = self.selected_children(),
            Command::SelectChildren => match self.selection[..] {
                _ if self.cropping.is_some() => self.stop_crop(),
                _ if self.path_edit.is_some() => self.path_edit = None,
                [id] if self.can_edit_path(id) => self.edit_path(id),
                [id] if self.selected_children().is_empty() && self.can_crop(id) => {
                    self.start_crop(id);
                }
                [id] if self.text_part(id, 0).is_some() => {
                    self.type_into(id, false);
                    self.select_all_text();
                }
                _ => self.selection = self.selected_children(),
            },
            Command::SelectParent => self.selection = self.selected_parents(),
            Command::SelectSameFill
            | Command::SelectSameStroke
            | Command::SelectSameStyle
            | Command::SelectSameComponent => self.selection = self.similar(command),
            Command::ZoomIn => self.zoom_by(ZOOM_STEP),
            Command::ZoomOut => self.zoom_by(1.0 / ZOOM_STEP),
            Command::ZoomActual => self.zoom_by(1.0 / self.view.zoom()),
            Command::ZoomFit => self.zoom_to_fit(),
            Command::ZoomSelection => self.zoom_to_selection(),
            Command::ToggleGuides => self.hides_guides = !self.hides_guides,
            Command::ToggleRulers => self.shows_rulers = !self.shows_rulers,
            Command::ToggleOutlines => self.shows_outlines = !self.shows_outlines,
            Command::TogglePixels => self.snaps_to_pixels = !self.snaps_to_pixels,
            Command::MoveTool => self.tool = Tool::Move,
            Command::ScaleTool => self.tool = Tool::Scale,
            Command::FrameTool => self.tool = Tool::Frame,
            Command::SectionTool => self.tool = Tool::Section,
            Command::PenTool => self.tool = Tool::Pen,
            Command::PencilTool => self.tool = Tool::Pencil,
            Command::BucketTool => self.tool = Tool::Bucket,
            Command::RectangleTool => self.tool = Tool::Rectangle,
            Command::EllipseTool => self.tool = Tool::Ellipse,
            Command::LineTool => self.tool = Tool::Line,
            Command::ArrowTool => self.tool = Tool::Arrow,
            Command::TextTool => self.tool = Tool::Text,
            Command::PolygonTool => self.tool = Tool::Polygon,
            Command::StickyTool => self.tool = Tool::Sticky,
            Command::RoundedTool => self.tool = Tool::Rounded,
            Command::DiamondTool => self.tool = Tool::Diamond,
            Command::ConnectorTool => self.tool = Tool::Connector,
            Command::MarkerTool => self.tool = Tool::Marker,
            Command::HighlighterTool => self.tool = Tool::Highlighter,
            Command::EraserTool => self.tool = Tool::Eraser,
            Command::StampTool => self.tool = Tool::Stamp,
            Command::TableTool => self.tool = Tool::Table,
            Command::CodeTool => self.tool = Tool::Code,
            Command::StarTool => self.tool = Tool::Star,
        }
    }

    /// Layers that come back are selected, so that work goes on where it was. If the step
    /// takes away everything that was selected, `old` is selected.
    fn go_through_history(&mut self, step: fn(&mut History, &mut Document), old: Vec<NodeId>) {
        let before = self.source.nodes().map(|(id, _)| id);
        let before: HashSet<_> = before
            .filter(|id| is_reachable(&self.source, *id))
            .collect();
        let had_selection = !self.selection.is_empty();
        step(&mut self.history, &mut self.source);
        self.refresh();
        let is_back = |parent: Parent| parent.node().is_some_and(|id| !before.contains(&id));
        let nodes = self.source.nodes();
        let back = nodes.filter(|(id, node)| !before.contains(id) && !is_back(node.parent));
        let back: Vec<_> = back.map(|(id, _)| id).collect();
        // Nothing of another page.
        let on_page = |ids: &[NodeId]| in_page_order(&self.document, self.page, ids);
        let back = on_page(&back);
        if !back.is_empty() {
            self.selection = back;
        } else if had_selection && self.selection.is_empty() {
            self.selection = on_page(&old);
        }
    }

    pub(crate) fn selected_nodes(&self) -> impl Iterator<Item = &Node> {
        self.selection
            .iter()
            .filter_map(|id| self.document.node(*id))
    }

    /// The layers beside the selected ones. Without a selection, or with layers from several
    /// places, those of the page. Hidden and locked ones cannot be clicked either.
    fn selectable(&self) -> Vec<NodeId> {
        let mut nodes = self.siblings();
        nodes.retain(|id| self.is_selectable(*id));
        nodes
    }

    fn is_selectable(&self, id: NodeId) -> bool {
        let node = self.document.node(id);
        node.is_some_and(|node| node.visible && !node.locked)
    }

    /// Selects the layer after the selected ones, in the order from back to front. After the
    /// last one comes the first again.
    fn select_beside(&mut self, is_backwards: bool) {
        let mut siblings = self.siblings();
        if is_backwards {
            siblings.reverse();
        }
        let selected = siblings.iter().rposition(|id| self.selection.contains(id));
        siblings.rotate_left(selected.map_or(0, |last| last + 1));
        let Some(next) = siblings.into_iter().find(|id| self.is_selectable(*id)) else {
            return;
        };
        if self.document.slides().contains(&next) {
            return self.show_slide(next);
        }
        self.selection = vec![next];
        // Nobody would see what is selected now.
        let bounds = self.scene().item(next).map(SceneItem::bounds);
        if let Some(bounds) = bounds.filter(|bounds| !bounds.overlaps(self.visible_area())) {
            let center = self.canvas_size().to_rect().center();
            let distance = center - self.view.to_screen(bounds.center());
            self.view = self.view.pan_by(distance);
        }
    }

    fn zoom_by(&mut self, factor: f64) {
        let center = self.canvas_size().to_rect().center();
        self.view = self.view.zoom_at(center, factor);
    }

    /// Everything in the parent that `selectable` means.
    fn siblings(&self) -> Vec<NodeId> {
        let mut parents = self.selected_nodes().map(|node| node.parent);
        let parent = match parents.next() {
            Some(first) if parents.all(|parent| parent == first) => first,
            None if let Some(slide) = self.current_slide() => Parent::Node(slide),
            _ => Parent::Page(self.page),
        };
        self.document.children(parent).unwrap_or_default().to_vec()
    }

    fn selected_children(&self) -> Vec<NodeId> {
        self.selected_nodes()
            .flat_map(|node| node.children.clone())
            .collect()
    }

    fn selected_parents(&self) -> Vec<NodeId> {
        let mut parents = vec![];
        for node in self.selected_nodes() {
            if let Parent::Node(parent) = node.parent
                && !parents.contains(&parent)
            {
                parents.push(parent);
            }
        }
        parents
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, kurbo};

    #[test]
    fn next_and_previous_go_around_and_skip_locked_layers() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let ids = [(); 4].map(|()| {
            let rect = kurbo::Rect::new(0.0, 0.0, 10.0, 10.0);
            let node = Node::rectangle(page, "Layer", rect, Color::hex(0));
            document.add_node(node).unwrap()
        });
        let mut editor = Editor::new(document);
        editor.selection = vec![ids[2]];
        editor.run(Command::ToggleLocked);
        // Also from a locked layer, it goes on from its place.
        editor.run(Command::SelectNext);
        assert_eq!(editor.selection, [ids[3]]);
        editor.selection.clear();
        for id in [ids[0], ids[1], ids[3], ids[0]] {
            editor.run(Command::SelectNext);
            assert_eq!(editor.selection, [id]);
        }
        for id in [ids[3], ids[1], ids[0]] {
            editor.run(Command::SelectPrevious);
            assert_eq!(editor.selection, [id]);
        }
        editor.selection = vec![ids[1], ids[0]];
        editor.run(Command::SelectNext);
        assert_eq!(editor.selection, [ids[3]]);
    }

    #[test]
    fn the_next_layer_is_always_visible() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        for x in [0.0, 50.0, 5000.0] {
            let rect = kurbo::Rect::new(x, 0.0, x + 10.0, 10.0);
            let node = Node::rectangle(page, "Layer", rect, Color::hex(0));
            document.add_node(node).unwrap();
        }
        let mut editor = Editor::new(document);
        editor.set_canvas_size((800.0, 600.0).into());
        editor.view = crate::View::default();
        editor.run(Command::SelectNext);
        editor.run(Command::SelectNext);
        assert_eq!(editor.view, crate::View::default());
        editor.run(Command::SelectNext);
        let center = editor.view.to_screen((5005.0, 5.0).into());
        assert_eq!(center, kurbo::Point::new(400.0, 300.0));

        let mut deck = Editor::new(Document::of_kind(DocumentKind::Deck));
        deck.set_canvas_size((800.0, 600.0).into());
        deck.run(Command::AddSlide);
        deck.selection = deck.document.slides()[..1].to_vec();
        deck.run(Command::SelectNext);
        let slide = deck.selection[0];
        assert_eq!(slide, deck.document.slides()[1]);
        let bounds = deck.scene().item(slide).unwrap().bounds();
        let shown = deck.view.to_affine().transform_rect_bbox(bounds);
        assert!(shown.x0 >= 0.0 && shown.x1 <= 800.0);
    }

    #[test]
    fn zooming_with_keys_keeps_the_center() {
        let mut editor = Editor::new(Document::new());
        editor.set_canvas_size((800.0, 600.0).into());
        let center = kurbo::Point::new(400.0, 300.0);
        let (zoom, before) = (editor.view.zoom(), editor.view.to_page(center));
        editor.run(Command::ZoomIn);
        assert_eq!(editor.view.zoom(), zoom * 2.0);
        assert!(editor.view.to_page(center).distance(before) < 1e-9);
        editor.run(Command::ZoomOut);
        assert_eq!(editor.view.zoom(), zoom);
    }

    #[test]
    fn every_command_is_in_the_table_once() {
        // `StarTool` is the last command of the enum.
        assert_eq!(COMMANDS.len(), Command::StarTool as usize + 1);
        for info in COMMANDS {
            assert_eq!(info.command.info().name, info.name);
        }
    }

    #[test]
    fn select_all_stays_beside_the_selection() {
        let mut editor = Editor::new(draftnook_doc::sample::cards(4));
        let ids = editor.document().pages()[0].children.clone();
        editor.run(Command::SelectAll);
        assert_eq!(editor.selection, ids);

        editor.set_locked(&ids[..1], true);
        editor.set_visible(&ids[1..2], false);
        editor.run(Command::SelectAll);
        assert_eq!(editor.selection, ids[2..]);

        editor.run(Command::Group);
        let group = editor.selection.clone();
        editor.selection = ids[2..3].to_vec();
        editor.run(Command::SelectAll);
        assert_eq!(editor.selection, ids[2..]);
        editor.selection = group.clone();
        editor.run(Command::SelectAll);
        assert_eq!(editor.selection, group);

        // Layers from two places: a layer and its group are never selected together.
        editor.selection = vec![ids[0], ids[2]];
        editor.run(Command::SelectAll);
        assert_eq!(editor.selection, group);
    }

    #[test]
    fn select_all_in_a_deck_means_the_slide() {
        let mut deck = Editor::new(Document::of_kind(DocumentKind::Deck));
        let slide = Parent::Node(deck.document().slides()[0]);
        let rect = kurbo::Rect::new(0.0, 0.0, 10.0, 10.0);
        let node = Node::rectangle(slide, "A", rect, Color::hex(0));
        let id = deck.source.add_node(node).unwrap();
        deck.refresh();
        deck.run(Command::SelectAll);
        assert_eq!(deck.selection, [id]);
    }

    #[test]
    fn layers_that_come_back_are_selected() {
        let mut editor = Editor::new(draftnook_doc::sample::cards(2));
        let ids = editor.document().pages()[0].children.clone();
        editor.selection = ids.clone();
        editor.run(Command::Delete);
        assert!(editor.selection.is_empty());
        editor.run(Command::Undo);
        assert_eq!(editor.selection, ids);

        // Another selection stays if nothing comes back.
        editor.run(Command::ToggleLocked);
        editor.selection = ids[..1].to_vec();
        editor.run(Command::Undo);
        assert_eq!(editor.selection, ids[..1]);
        editor.selection = ids.clone();

        for command in [
            Command::Group,
            Command::Duplicate,
            Command::Union,
            Command::CreateComponent,
            Command::AddAutoLayout,
            Command::Flatten,
        ] {
            editor.run(command);
            let new = editor.selection.clone();
            assert_ne!(new, ids, "{command:?}");
            editor.run(Command::Undo);
            assert_eq!(editor.selection, ids, "{command:?}");
            editor.run(Command::Redo);
            assert_eq!(editor.selection, new, "{command:?}");
            editor.run(Command::Undo);
        }

        // A component that an instance needs only moves to a hidden page.
        editor.run(Command::CreateComponent);
        let component = editor.selection.clone();
        editor.run(Command::Duplicate);
        editor.selection = component.clone();
        editor.run(Command::Delete);
        assert!(editor.selection.is_empty());
        editor.run(Command::Undo);
        assert_eq!(editor.selection, component);
    }

    #[test]
    fn hiding_and_locking_can_be_undone() {
        let mut editor = Editor::new(draftnook_doc::sample::cards(2));
        let ids = editor.document().pages()[0].children.clone();
        let count = |editor: &Editor| editor.scene().items.len();
        editor.set_visible(&ids[..1], false);
        editor.selection = ids.clone();
        // One of the two is still visible, so the first press hides both.
        editor.run(Command::ToggleVisible);
        assert_eq!(count(&editor), 0);
        editor.run(Command::ToggleVisible);
        assert_eq!(count(&editor), 2);
        editor.run(Command::ToggleLocked);
        assert!(editor.scene().items.iter().all(|item| item.locked));
        editor.run(Command::Undo);
        assert!(editor.scene().items.iter().all(|item| !item.locked));
    }

    #[test]
    fn no_shortcut_is_used_twice() {
        let mut seen = HashSet::new();
        for shortcut in COMMANDS.iter().flat_map(|info| info.shortcuts) {
            assert!(seen.insert(shortcut), "{shortcut} is used twice");
        }
    }
}
