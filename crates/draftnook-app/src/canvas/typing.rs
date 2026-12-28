//! Connects the keyboard with the text that is being edited on the canvas, and draws the
//! caret and the selection.

use draftnook_doc::kurbo::{Point, Rect as PageRect};
use draftnook_editor::{Editor, Motion, TextCursor};
use draftnook_ui::Theme;
use eframe::egui::output::IMEOutput;
use eframe::egui::{
    Event, EventFilter, IMEPurpose, Id, ImeEvent, Key, Modifiers, Rect, Sense, Shape, Stroke, Ui,
    Vec2,
};

use crate::canvas::overlay;

/// How long the caret is visible, and then hidden, in seconds.
const BLINK: f64 = 0.5;

fn id() -> Id {
    Id::unique("text on the canvas")
}

/// Whether keys belong to the text on the canvas.
pub fn has_focus(ui: &Ui) -> bool {
    ui.memory(|memory| memory.has_focus(id()))
}

/// A click on the text ends typing in a field of the inspector.
pub fn take_focus(ui: &Ui) {
    ui.memory_mut(|memory| memory.request_focus(id()));
}

/// Passes keys on. Call this before anything else reads them.
pub fn read(ui: &Ui, editor: &mut Editor) {
    if !editor.is_typing() {
        if has_focus(ui) {
            ui.memory_mut(|memory| memory.surrender_focus(id()));
        }
        return;
    }
    // A field of the inspector may take the focus for a while, for example to change the
    // size of the text. A click on the canvas brings it back.
    let is_elsewhere = ui.memory(|memory| memory.focused().is_some_and(|focus| focus != id()));
    if is_elsewhere {
        return;
    }
    // egui takes the focus away from everything that is not a widget of this frame.
    let nowhere = Rect::from_min_size(ui.max_rect().min, Vec2::ZERO);
    ui.interact(nowhere, id(), Sense::focusable_noninteractive());
    ui.memory_mut(|memory| {
        // Asking again would remove the filter for the next frame.
        if !memory.has_focus(id()) {
            memory.request_focus(id());
        }
        // Without this, egui would use these keys to go to the next control.
        let filter = EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        };
        memory.set_focus_lock_filter(id(), filter);
    });
    for event in ui.input(|input| input.events.clone()) {
        match event {
            Event::Text(text) | Event::Paste(text) => editor.insert_text(&text),
            Event::Ime(ImeEvent::Preedit { text, .. }) => editor.compose_text(&text),
            Event::Ime(ImeEvent::Commit(text)) => {
                editor.compose_text("");
                // Empty if the input was cancelled. Then a selected part must stay.
                if !text.is_empty() {
                    editor.insert_text(&text);
                }
            }
            Event::Copy | Event::Cut => {
                if let Some(text) = editor.selected_text() {
                    ui.ctx().copy_text(text.to_owned());
                    if event == Event::Cut {
                        editor.delete_text(Motion::Left);
                    }
                }
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => press(editor, key, modifiers),
            _ => {}
        }
    }
}

fn press(editor: &mut Editor, key: Key, modifiers: Modifiers) {
    #[cfg(target_os = "macos")]
    let word = modifiers.alt;
    #[cfg(not(target_os = "macos"))]
    let word = modifiers.ctrl;

    #[cfg(target_os = "macos")]
    let line = modifiers.mac_cmd;
    #[cfg(not(target_os = "macos"))]
    let line = false;

    let motion = match key {
        Key::ArrowLeft if line => Motion::LineStart,
        Key::ArrowLeft if word => Motion::WordLeft,
        Key::ArrowLeft => Motion::Left,
        Key::ArrowRight if line => Motion::LineEnd,
        Key::ArrowRight if word => Motion::WordRight,
        Key::ArrowRight => Motion::Right,
        Key::ArrowUp if line => Motion::Start,
        Key::ArrowUp => Motion::Up,
        Key::ArrowDown if line => Motion::End,
        Key::ArrowDown => Motion::Down,
        Key::Home if word || line => Motion::Start,
        Key::Home => Motion::LineStart,
        Key::End if word || line => Motion::End,
        Key::End => Motion::LineEnd,
        Key::Backspace if line => return editor.delete_text(Motion::LineStart),
        Key::Backspace if word => return editor.delete_text(Motion::WordLeft),
        Key::Backspace => return editor.delete_text(Motion::Left),
        Key::Delete if word => return editor.delete_text(Motion::WordRight),
        Key::Delete => return editor.delete_text(Motion::Right),
        Key::Enter => return editor.insert_text("\n"),
        Key::Tab => return editor.press_tab(modifiers.shift),
        Key::A if modifiers.command => return editor.select_all_text(),
        _ => return,
    };
    editor.move_caret(motion, modifiers.shift);
}

pub fn show(ui: &Ui, theme: &Theme, editor: &Editor) {
    let Some(TextCursor {
        transform,
        caret,
        selection,
        composition,
    }) = editor.text_cursor()
    else {
        return;
    };
    let place = |point: Point| overlay::position(ui, editor, transform * point);
    for rect in selection {
        let corners = overlay::corners(ui, editor, transform, rect).to_vec();
        let color = theme.canvas_selection.gamma_multiply(0.3);
        ui.painter()
            .add(Shape::convex_polygon(corners, color, Stroke::NONE));
    }
    for PageRect { x0, y1, x1, .. } in composition {
        let ends = [place(Point::new(x0, y1)), place(Point::new(x1, y1))];
        ui.painter()
            .line_segment(ends, Stroke::new(1.0, theme.canvas_selection));
    }
    let ends = [(caret.x0, caret.y0), (caret.x0, caret.y1)].map(|end| place(end.into()));
    if has_focus(ui) {
        // This turns input methods on. Windows opens their window next to the caret.
        ui.output_mut(|output| {
            output.ime = Some(IMEOutput {
                purpose: IMEPurpose::Normal,
                rect: ui.max_rect(),
                cursor_rect: Rect::from_two_pos(ends[0], ends[1]),
                should_interrupt_composition: false,
            });
        });
    }
    // Moving the caret starts the blinking again, so it is visible where it arrives.
    let now = ui.input(|input| input.time);
    let last = ui.data_mut(|data| {
        let last = data.get_temp_mut_or(id(), (caret_key(caret), now));
        if last.0 != caret_key(caret) {
            *last = (caret_key(caret), now);
        }
        last.1
    });
    let phase = (now - last) % (2.0 * BLINK);
    if phase < BLINK {
        ui.painter()
            .line_segment(ends, Stroke::new(1.5, theme.canvas_selection));
    }
    let next = BLINK - now.rem_euclid(BLINK);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(next));
}

fn caret_key(caret: PageRect) -> (f64, f64) {
    (caret.x0, caret.y0)
}
