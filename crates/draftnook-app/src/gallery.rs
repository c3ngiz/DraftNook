//! The widget gallery: every control of `draftnook-ui` in one window.
//!
//! Start it with `cargo run -- --gallery`.

use draftnook_ui::Theme;
use eframe::egui::{self, RichText, ScrollArea};

pub struct GalleryApp {
    theme: Theme,
}

impl GalleryApp {
    pub fn new(theme: Theme) -> Self {
        Self { theme }
    }
}

impl eframe::App for GalleryApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading("Widget gallery");
                let hint = "Use the mouse, or Tab, Space, Enter and the arrow keys.";
                ui.label(RichText::new(hint).color(self.theme.text_muted));
            });
        });
    }
}
