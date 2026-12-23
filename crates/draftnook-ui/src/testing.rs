//! Runs widgets without a window, so tests can press keys and click.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui, vec2};

pub static INTER: &[u8] = include_bytes!("../../draftnook-text/assets/InterVariable.ttf");

pub struct Screen {
    ctx: egui::Context,
    time: f64,
}

impl Screen {
    pub fn new() -> Self {
        let ctx = egui::Context::default();
        crate::apply(&ctx, &crate::tokens::DARK, INTER);
        let mut screen = Self { ctx, time: 0.0 };
        // egui needs one frame before the fonts are ready.
        screen.frame(vec![], |_| {});
        screen
    }

    /// Shows one frame that receives these events.
    pub fn frame(&mut self, events: Vec<Event>, mut show: impl FnMut(&mut Ui)) {
        self.time += 0.1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let output = self.ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| show(ui));
        });
        output.drop_without_applying_deltas();
    }

    pub fn press(&mut self, key: Key, show: impl FnMut(&mut Ui)) {
        self.press_with(Modifiers::NONE, key, show);
    }

    pub fn press_with(&mut self, modifiers: Modifiers, key: Key, mut show: impl FnMut(&mut Ui)) {
        for pressed in [true, false] {
            let event = Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            };
            self.frame(vec![Event::ModifiersChanged(modifiers), event], &mut show);
        }
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)], &mut show);
    }

    pub fn click(&mut self, position: Pos2, mut show: impl FnMut(&mut Ui)) {
        self.frame(vec![Event::PointerMoved(position)], &mut show);
        for pressed in [true, false] {
            self.frame(vec![pointer(position, pressed)], &mut show);
        }
    }
}

pub fn pointer(position: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
