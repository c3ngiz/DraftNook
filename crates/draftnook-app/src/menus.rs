//! What is in the main menu and in the context menus. Names, shortcuts and whether a
//! command is possible all come from the command table.

use std::sync::LazyLock;

use draftnook_editor::{COMMANDS, Command, Editor};
use draftnook_ui::{Icon, MenuItem, Theme, icon_button};
use eframe::egui::Ui;

use crate::shortcuts;

static DISPLAY_SHORTCUTS: LazyLock<Vec<String>> = LazyLock::new(|| {
    COMMANDS
        .iter()
        .map(|info| shortcuts::display(info.shortcut()))
        .collect()
});

pub fn shortcut(command: Command) -> &'static str {
    COMMANDS
        .iter()
        .position(|info| info.command == command)
        .and_then(|index| DISPLAY_SHORTCUTS.get(index))
        .map_or("", String::as_str)
}

/// Commands that belong together, and a line between them and the next ones.
pub type Sections = &'static [&'static [Command]];

/// The button that changes the theme shows where a click leads.
pub fn theme_button(theme: &Theme) -> (Icon, &'static str) {
    match theme.is_dark {
        true => (Icon::Sun, "Light theme"),
        false => (Icon::Moon, "Dark theme"),
    }
}

pub const MAIN: &[(&str, Sections)] = &[
    (
        "File",
        &[
            &[
                Command::NewFile,
                Command::NewBoard,
                Command::NewDeck,
                Command::OpenFile,
                Command::ShowLibrary,
                Command::NewWindow,
                Command::Save,
                Command::SaveAs,
            ],
            &[
                Command::PlaceImage,
                Command::Export,
                Command::ExportPdf,
                Command::ExportSlides,
                Command::ExportSlide,
            ],
            &[Command::PublishLibrary, Command::Libraries],
            &[Command::ExportVariables, Command::ImportVariables],
            &[Command::Settings, Command::Shortcuts],
        ],
    ),
    (
        "Edit",
        &[
            &[Command::Undo, Command::Redo],
            &[
                Command::Cut,
                Command::Copy,
                Command::CopyAsPng,
                Command::CopyAsSvg,
                Command::CopyAsCss,
                Command::Paste,
                Command::PasteInPlace,
                Command::PasteOver,
                Command::Duplicate,
                Command::Delete,
            ],
            &[Command::CopyProperties, Command::PasteProperties],
            &[Command::Find],
            &[
                Command::SelectAll,
                Command::SelectNext,
                Command::SelectPrevious,
                Command::SelectChildren,
                Command::SelectParent,
            ],
            &[
                Command::SelectSameFill,
                Command::SelectSameStroke,
                Command::SelectSameStyle,
                Command::SelectSameComponent,
            ],
        ],
    ),
    (
        "View",
        &[
            &[
                Command::ZoomIn,
                Command::ZoomOut,
                Command::ZoomActual,
                Command::ZoomFit,
                Command::ZoomSelection,
            ],
            &[
                Command::ToggleRulers,
                Command::ToggleGuides,
                Command::TogglePixels,
            ],
            &[
                Command::ToggleOutlines,
                Command::ToggleInterface,
                Command::ToggleTheme,
            ],
            &[
                Command::Present,
                Command::DevMode,
                Command::Variables,
                Command::Palette,
            ],
        ],
    ),
    (
        "Object",
        &[GROUPING, &SHAPES, PATHS, COMPONENT, ORDER, STATE, TABLE],
    ),
    (
        "Arrange",
        &[
            &[
                Command::AlignLeft,
                Command::AlignCenters,
                Command::AlignRight,
            ],
            &[
                Command::AlignTop,
                Command::AlignMiddles,
                Command::AlignBottom,
            ],
            &[
                Command::DistributeHorizontally,
                Command::DistributeVertically,
                Command::TidyUp,
            ],
            &[Command::FlipHorizontal, Command::FlipVertical],
        ],
    ),
    ("Page", PAGE),
    (
        "Tools",
        &[
            &[
                Command::MoveTool,
                Command::ScaleTool,
                Command::FrameTool,
                Command::SectionTool,
                Command::PenTool,
                Command::PencilTool,
                Command::BucketTool,
                Command::TextTool,
            ],
            &[
                Command::RectangleTool,
                Command::EllipseTool,
                Command::LineTool,
                Command::ArrowTool,
                Command::PolygonTool,
                Command::StarTool,
            ],
            &[
                Command::StickyTool,
                Command::RoundedTool,
                Command::DiamondTool,
                Command::ConnectorTool,
                Command::MarkerTool,
                Command::HighlighterTool,
                Command::EraserTool,
                Command::StampTool,
                Command::TableTool,
                Command::CodeTool,
            ],
            &[Command::PickColor],
        ],
    ),
];

const GROUPING: &[Command] = &[
    Command::Group,
    Command::WrapInFrame,
    Command::AddAutoLayout,
    Command::RemoveAutoLayout,
    Command::Ungroup,
    Command::ToggleMask,
    Command::FillWithPattern,
];
pub const SHAPES: [Command; 4] = [
    Command::Union,
    Command::Subtract,
    Command::Intersect,
    Command::Exclude,
];
const PATHS: &[Command] = &[
    Command::Flatten,
    Command::OutlineStrokes,
    Command::ConvertText,
    Command::Simplify,
    Command::JoinPoints,
];
const COMPONENT: &[Command] = &[
    Command::CreateComponent,
    Command::CombineVariants,
    Command::GoToComponent,
    Command::ResetInstance,
    Command::DetachInstance,
    Command::RestoreComponent,
];
const ORDER: &[Command] = &[
    Command::BringToFront,
    Command::BringForward,
    Command::SendBackward,
    Command::SendToBack,
];
const STATE: &[Command] = &[
    Command::Rename,
    Command::ToggleVisible,
    Command::ToggleLocked,
];

const TABLE: &[Command] = &[
    Command::AddRow,
    Command::MoveRowUp,
    Command::MoveRowDown,
    Command::RemoveRow,
    Command::AddColumn,
    Command::MoveColumnLeft,
    Command::MoveColumnRight,
    Command::RemoveColumn,
];

/// For selected layers, on the canvas and in the list.
pub const LAYERS: Sections = &[
    &[
        Command::Cut,
        Command::Copy,
        Command::CopyAsPng,
        Command::CopyAsSvg,
        Command::CopyAsCss,
        Command::Paste,
        Command::PasteOver,
        Command::Duplicate,
        Command::Delete,
    ],
    &[Command::CopyProperties, Command::PasteProperties],
    ORDER,
    GROUPING,
    &SHAPES,
    PATHS,
    COMPONENT,
    STATE,
];

/// For the canvas where nothing is selected.
pub const CANVAS: Sections = &[
    &[Command::Paste, Command::PasteInPlace, Command::PlaceImage],
    &[Command::ZoomActual, Command::ZoomFit],
];

pub const SLIDE: Sections = &[&[Command::AddSlide, Command::Duplicate, Command::Delete]];

pub const PAGE: Sections = &[
    &[Command::AddSlide],
    &[Command::AddPage, Command::DuplicatePage],
    &[Command::RenamePage, Command::DeletePage],
];

pub fn item(editor: &Editor, command: Command) -> MenuItem<'static, Command> {
    let info = command.info();
    MenuItem {
        action: command,
        label: info.name,
        shortcut: shortcut(command),
        enabled: editor.is_enabled(command),
    }
}

pub fn sections(editor: &Editor, sections: Sections) -> Vec<Vec<MenuItem<'static, Command>>> {
    let kind = editor.document().kind();
    let items = |commands: &&[Command]| {
        let commands = commands.iter().filter(|command| command.works_on(kind));
        let items = commands.map(|command| item(editor, *command));
        items.collect()
    };
    let sections = sections.iter().map(items);
    sections
        .filter(|items: &Vec<_>| !items.is_empty())
        .collect()
}

/// A button for the command, with its name and shortcut. Returns whether it was clicked.
pub fn command_button(ui: &mut Ui, theme: &Theme, command: Command, icon: Icon) -> bool {
    let info = command.info();
    let keys = shortcut(command);
    let keys = Some(keys).filter(|keys| !keys.is_empty());
    icon_button(ui, theme, icon, info.name, keys, false).clicked()
}

/// Buttons for several commands. Returns the one that was clicked.
pub fn command_buttons(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    buttons: &[(Command, Icon)],
) -> Option<Command> {
    let mut clicked = None;
    for (command, icon) in buttons {
        let button = |ui: &mut Ui| command_button(ui, theme, *command, *icon);
        let is_enabled = editor.is_enabled(*command);
        if ui.add_enabled_ui(is_enabled, button).inner {
            clicked = Some(*command);
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_editor::COMMANDS;

    #[test]
    fn every_command_is_in_the_main_menu_once() {
        let sections = MAIN.iter().flat_map(|(_, sections)| *sections);
        let all: Vec<_> = sections.flat_map(|commands| *commands).collect();
        for info in COMMANDS {
            let count = all.iter().filter(|other| ***other == info.command).count();
            assert_eq!(count, 1, "{}", info.name);
        }
    }
}
