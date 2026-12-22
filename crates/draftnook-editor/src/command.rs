use crate::Editor;

/// Everything that can be started with a shortcut or from a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    ZoomActual,
    ZoomFit,
    ZoomSelection,
}

pub struct CommandInfo {
    pub command: Command,
    pub name: &'static str,
    /// The first one is shown in menus. The last part is the name of a key.
    pub shortcuts: &'static [&'static str],
}

/// The only place where names and shortcuts are written down.
pub const COMMANDS: &[CommandInfo] = &[
    info(Command::Undo, "Undo", &["Ctrl+Z"]),
    info(Command::Redo, "Redo", &["Ctrl+Shift+Z", "Ctrl+Y"]),
    info(Command::ZoomActual, "Zoom to 100%", &["Ctrl+0"]),
    info(Command::ZoomFit, "Fit all", &["Shift+1"]),
    info(Command::ZoomSelection, "Zoom to selection", &["Shift+2"]),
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

impl Editor {
    pub fn is_enabled(&self, command: Command) -> bool {
        match command {
            Command::Undo => self.history.can_undo(),
            Command::Redo => self.history.can_redo(),
            Command::ZoomActual | Command::ZoomFit => true,
            Command::ZoomSelection => !self.selection.is_empty(),
        }
    }

    /// Does nothing if the command is not possible at the moment.
    pub fn run(&mut self, command: Command) {
        if !self.is_enabled(command) {
            return;
        }
        match command {
            Command::Undo => {
                self.history.undo(&mut self.document);
                self.refresh();
            }
            Command::Redo => {
                self.history.redo(&mut self.document);
                self.refresh();
            }
            Command::ZoomActual => {
                let center = self.canvas_size().to_rect().center();
                self.view = self.view.zoom_at(center, 1.0 / self.view.zoom());
            }
            Command::ZoomFit => self.zoom_to_fit(),
            Command::ZoomSelection => self.zoom_to_selection(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn no_shortcut_is_used_twice() {
        let mut seen = HashSet::new();
        for shortcut in COMMANDS.iter().flat_map(|info| info.shortcuts) {
            assert!(seen.insert(shortcut), "{shortcut} is used twice");
        }
    }
}
