//! Connects keys with commands.

use draftnook_doc::kurbo::Vec2;
use draftnook_editor::{COMMANDS, Command};
use eframe::egui::{Event, Key, Modifiers, Ui};

use crate::canvas::typing;

/// Keys belong to a text field while someone types in it, to a text on the canvas, or to
/// an open dialog.
pub fn are_blocked(ui: &Ui) -> bool {
    ui.ctx().text_edit_focused()
        || typing::has_focus(ui)
        || ui.memory(|memory| memory.top_modal_layer().is_some())
}

/// The commands whose shortcuts were pressed since the last frame, in order.
pub fn pressed(ui: &Ui) -> Vec<Command> {
    // These also work inside of a text on the canvas.
    let always = [Command::Undo, Command::Redo, Command::Save, Command::SaveAs];
    let is_typing = typing::has_focus(ui);
    if are_blocked(ui) && !is_typing {
        return vec![];
    }
    // A focused button reacts to Enter itself.
    let has_focus = ui.memory(|memory| memory.focused().is_some());
    ui.input(|input| {
        let events = input.events.iter().filter(|event| {
            !(has_focus
                && matches!(
                    event,
                    Event::Key {
                        key: Key::Enter,
                        ..
                    }
                ))
        });
        let commands = events.filter_map(command);
        commands
            .filter(|command| !is_typing || always.contains(command))
            .collect()
    })
}

/// Whether this shortcut was pressed, also in a dialog. Nothing else gets the key then.
pub fn take(ui: &Ui, wanted: Command) -> bool {
    ui.input_mut(|input| {
        let count = input.events.len();
        input.events.retain(|event| command(event) != Some(wanted));
        input.events.len() < count
    })
}

/// Whether holding the key down runs the command again and again. The others run once, or
/// a key held a little too long would make groups inside of groups.
fn repeats(command: Command) -> bool {
    matches!(
        command,
        Command::Undo
            | Command::Redo
            | Command::Duplicate
            | Command::BringForward
            | Command::SendBackward
            | Command::SelectNext
            | Command::SelectPrevious
            | Command::ZoomIn
            | Command::ZoomOut
    )
}

fn command(event: &Event) -> Option<Command> {
    let Event::Key {
        key,
        physical_key,
        pressed: true,
        repeat,
        modifiers,
    } = event
    else {
        return None;
    };
    let mut modifiers = *modifiers;
    if *key == Key::Plus {
        // On some keyboards, + needs Shift.
        modifiers.shift = false;
    }
    let info = COMMANDS.iter().find(|info| {
        info.shortcuts.iter().any(|shortcut| {
            parse(shortcut).is_some_and(|(wanted_modifiers, wanted)| {
                // With Shift, a digit key types "!" or similar, so its place on the
                // keyboard counts. Letters must go by what they type: on a German
                // keyboard, Z and Y have swapped places.
                let is_digit = Key::Num0 <= wanted && wanted <= Key::Num9;
                let same_key = *key == wanted || (is_digit && *physical_key == Some(wanted));
                same_key && modifiers.matches_exact(wanted_modifiers)
            })
        })
    })?;
    // egui finds repeats by what a key types. After Shift+1 it still waits for the end of "!"
    // if Shift was released first, so every later press would look like a repeat.
    let is_other_sign =
        physical_key.is_some_and(|place| Key::Num0 <= place && place <= Key::Num9 && place != *key);
    (!repeat || is_other_sign || repeats(info.command)).then_some(info.command)
}

/// Copying, cutting and pasting of layers. The system reports these as events of their own.
pub fn clipboard_events(ui: &Ui) -> Vec<Event> {
    if are_blocked(ui) {
        return vec![];
    }
    let is_clipboard = |event: &&Event| {
        matches!(
            event,
            Event::Copy | Event::Cut | Event::Paste(_) | Event::PasteImage(_)
        )
    };
    ui.input(|input| input.events.iter().filter(is_clipboard).cloned().collect())
}

/// How far the arrow keys move the selection. The second step is with Shift.
pub fn nudge(ui: &Ui, [step, large_step]: [f64; 2]) -> Vec2 {
    // egui uses the arrow keys to move between widgets while one of them has the focus.
    if ui.memory(|memory| memory.focused().is_some()) {
        return Vec2::ZERO;
    }
    ui.input(|input| {
        // Together with Ctrl, the arrow keys are shortcuts.
        if input.modifiers.command {
            return Vec2::ZERO;
        }
        let times = |key| f64::from(input.num_presses(key) as u32);
        let direction = Vec2::new(
            times(Key::ArrowRight) - times(Key::ArrowLeft),
            times(Key::ArrowDown) - times(Key::ArrowUp),
        );
        direction
            * if input.modifiers.shift {
                large_step
            } else {
                step
            }
    })
}

/// Every way to write a shortcut becomes the same one.
pub fn normal(text: &str) -> Option<String> {
    let parts = text.split('+').map(|part| {
        let part = part.trim();
        let mut letters = part.chars();
        let first = letters.next().map(|first| first.to_ascii_uppercase());
        first.into_iter().chain(letters).collect::<String>()
    });
    let (modifiers, key) = parse(&parts.collect::<Vec<_>>().join("+"))?;
    Some(written(modifiers, key))
}

/// The reverse of `parse`.
pub fn written(modifiers: Modifiers, key: Key) -> String {
    let names = [
        (modifiers.command, "Ctrl+"),
        (modifiers.shift, "Shift+"),
        (modifiers.alt, "Alt+"),
    ];
    let names = names.iter().filter(|(is_down, _)| *is_down);
    names.map(|(_, name)| *name).chain([key.name()]).collect()
}

/// Reads text like "Ctrl+Shift+Z".
fn parse(shortcut: &str) -> Option<(Modifiers, Key)> {
    let mut modifiers = Modifiers::NONE;
    let mut parts = shortcut.split('+');
    let key = Key::from_name(parts.next_back()?)?;
    for part in parts {
        modifiers |= match part {
            // egui calls the Ctrl key of Windows COMMAND.
            "Ctrl" => Modifiers::COMMAND,
            "Shift" => Modifiers::SHIFT,
            "Alt" => Modifiers::ALT,
            _ => return None,
        };
    }
    Some((modifiers, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, physical_key: Key, modifiers: Modifiers) -> Option<Command> {
        command(&Event::Key {
            key,
            physical_key: Some(physical_key),
            pressed: true,
            repeat: false,
            modifiers,
        })
    }

    #[test]
    fn every_shortcut_is_understood() {
        for shortcut in COMMANDS.iter().flat_map(|info| info.shortcuts) {
            assert!(parse(shortcut).is_some(), "{shortcut}");
        }
    }

    #[test]
    fn a_typed_shortcut_gets_its_usual_form() {
        assert_eq!(normal("shift + ctrl+k").as_deref(), Some("Ctrl+Shift+K"));
        assert_eq!(normal("enter").as_deref(), Some("Enter"));
        for wrong in ["", "Ctrl", "Hello", "Ctrl+Hello"] {
            assert_eq!(normal(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn only_some_commands_repeat_while_a_key_is_held() {
        let hold = |key| {
            command(&Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: true,
                modifiers: Modifiers::CTRL | Modifiers::COMMAND,
            })
        };
        assert_eq!(hold(Key::G), None);
        assert_eq!(hold(Key::Z), Some(Command::Undo));
    }

    #[test]
    fn plus_minus_and_equals_zoom() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        for (key, wanted) in [
            (Key::Plus, Command::ZoomIn),
            (Key::Equals, Command::ZoomIn),
            (Key::Minus, Command::ZoomOut),
        ] {
            assert_eq!(press(key, key, ctrl), Some(wanted));
        }
        let with_shift = press(Key::Plus, Key::Equals, ctrl | Modifiers::SHIFT);
        assert_eq!(with_shift, Some(Command::ZoomIn));
    }

    #[test]
    fn a_digit_works_again_after_shift_was_released_first() {
        let ctx = eframe::egui::Context::default();
        let key = |key, pressed, modifiers| Event::Key {
            key,
            physical_key: Some(Key::Num1),
            pressed,
            repeat: false,
            modifiers,
        };
        for _ in 0..2 {
            let mut found = vec![];
            for event in [
                key(Key::Exclamationmark, true, Modifiers::SHIFT),
                key(Key::Num1, false, Modifiers::NONE),
            ] {
                let input = eframe::egui::RawInput {
                    events: vec![event],
                    ..Default::default()
                };
                let output = ctx.run_ui(input, |ui| found.extend(pressed(ui)));
                output.drop_without_applying_deltas();
            }
            assert_eq!(found, [Command::ZoomFit]);
        }
    }

    #[test]
    fn letters_go_by_what_they_type() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        assert_eq!(press(Key::Z, Key::Y, ctrl), Some(Command::Undo));
        assert_eq!(press(Key::Y, Key::Z, ctrl), Some(Command::Redo));
        assert_eq!(press(Key::Z, Key::Z, Modifiers::NONE), None);
    }

    #[test]
    fn the_interface_can_be_hidden_on_a_german_keyboard() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        for key in [Key::Period, Key::Backslash] {
            let command = press(key, key, ctrl);
            assert_eq!(command, Some(Command::ToggleInterface));
        }
    }

    #[test]
    fn digits_go_by_their_place() {
        let key = press(Key::Exclamationmark, Key::Num1, Modifiers::SHIFT);
        assert_eq!(key, Some(Command::ZoomFit));
    }
}
