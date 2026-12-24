//! Dev mode: everything can be selected and measured, but not changed.

use draftnook_doc::kurbo::Point;

use crate::canvas::pick::PickMode;
use crate::{Command, Editor, Modifiers, Tool};

impl Command {
    /// A list of what is allowed, so that a new command is not by accident.
    pub(crate) fn works_in_dev_mode(self) -> bool {
        matches!(
            self,
            Self::Palette
                | Self::DevMode
                | Self::Present
                | Self::NewFile
                | Self::NewBoard
                | Self::NewDeck
                | Self::ShowLibrary
                | Self::NewWindow
                | Self::Settings
                | Self::ToggleTheme
                | Self::Shortcuts
                | Self::OpenFile
                | Self::Save
                | Self::SaveAs
                | Self::Export
                | Self::ExportPdf
                | Self::ExportVariables
                | Self::Copy
                | Self::CopyAsPng
                | Self::CopyAsSvg
                | Self::CopyAsCss
                | Self::GoToComponent
                | Self::SelectAll
                | Self::SelectNext
                | Self::SelectPrevious
                | Self::SelectChildren
                | Self::SelectParent
                | Self::SelectSameFill
                | Self::SelectSameStroke
                | Self::SelectSameStyle
                | Self::SelectSameComponent
                | Self::ZoomIn
                | Self::ZoomOut
                | Self::ZoomActual
                | Self::ZoomFit
                | Self::ZoomSelection
                | Self::ToggleGuides
                | Self::ToggleRulers
                | Self::ToggleOutlines
                | Self::ToggleInterface
        )
    }
}

impl Editor {
    pub fn is_dev_mode(&self) -> bool {
        self.dev_mode
    }

    pub(crate) fn toggle_dev_mode(&mut self) {
        self.stop_crop();
        self.path_edit = None;
        self.stop_place = None;
        self.tool = Tool::Move;
        self.dev_mode = !self.dev_mode;
    }

    /// Selects what is under the pointer. There is nothing to drag.
    pub(crate) fn press_in_dev_mode(&mut self, now: Point, modifiers: Modifiers) {
        let mode = match modifiers.ctrl {
            true => PickMode::Deepest,
            false => PickMode::Click,
        };
        match self.pick(now, mode) {
            Some(hit) if modifiers.shift => self.toggle(hit),
            hit => self.selection = Vec::from_iter(hit),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{COMMANDS, PastePlace};
    use draftnook_doc::kurbo::Vec2;
    use draftnook_doc::{Node, NodeId, Page, sample};

    /// Without the number for the next layer, which only counts up.
    fn state(editor: &Editor) -> (Vec<Page>, Vec<(NodeId, Node)>) {
        let nodes = editor.source().nodes();
        let nodes = nodes.map(|(id, node)| (id, node.clone())).collect();
        (editor.source().pages().to_vec(), nodes)
    }

    #[test]
    fn nothing_changes_the_document() {
        let mut editor = Editor::new(sample::cards(10));
        let node = editor.scene().items[0].node;
        editor.select(node);
        let copied = editor.copy().unwrap();
        // So that there is something to undo.
        editor.nudge(Vec2::new(5.0, 0.0));
        editor.run(Command::DevMode);
        let before = state(&editor);

        for info in COMMANDS {
            if info.command != Command::DevMode {
                editor.select(node);
                editor.run(info.command);
                assert_eq!(state(&editor), before, "{:?}", info.command);
                assert_eq!(editor.tool, Tool::Move);
            }
        }
        editor.select(node);
        editor.nudge(Vec2::new(5.0, 0.0));
        editor.rename(node, "Other");
        editor.add_page();
        editor.duplicate_page(editor.page());
        editor.paste(&copied, PastePlace::Center);
        editor.set_visible(&[node], false);
        let place = editor.scene().item(node).unwrap().bounds();
        let screen = editor.view.to_screen(place.center());
        editor.pointer_down(screen, Modifiers::NONE);
        editor.pointer_move(screen + Vec2::new(50.0, 50.0), Modifiers::NONE);
        editor.pointer_up();
        editor.double_click(screen);
        assert!(!editor.is_typing());
        assert_eq!(state(&editor), before);
        assert_eq!(editor.scene().item(node).unwrap().bounds(), place);
        assert_eq!(editor.selection().len(), 1);

        editor.run(Command::DevMode);
        editor.run(Command::Undo);
        assert_ne!(state(&editor), before);
    }
}
