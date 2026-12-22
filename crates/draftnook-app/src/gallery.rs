//! The widget gallery: every control of `draftnook-ui` in one window.
//!
//! Start it with `cargo run -- --gallery`.

use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Icon, Theme, button, fonts, icon_button};
use eframe::egui::{self, RichText, ScrollArea, Ui};

pub struct GalleryApp {
    theme: Theme,
    clicks: u32,
    tool: &'static str,
}

impl GalleryApp {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            clicks: 0,
            tool: "Move",
        }
    }

    fn buttons(&mut self, ui: &mut Ui) {
        let kinds = [
            ("Primary", ButtonKind::Primary),
            ("Secondary", ButtonKind::Secondary),
            ("Danger", ButtonKind::Danger),
        ];
        ui.horizontal(|ui| {
            for (label, kind) in kinds {
                if button(ui, &self.theme, label, kind).clicked() {
                    self.clicks += 1;
                }
            }
            ui.label(format!("{} clicks", self.clicks));
        });
        ui.add_enabled_ui(false, |ui| {
            ui.horizontal(|ui| {
                for (label, kind) in kinds {
                    button(ui, &self.theme, label, kind);
                }
                ui.label("Disabled");
            });
        });
    }

    fn icon_buttons(&mut self, ui: &mut Ui) {
        let tools = [
            (Icon::MousePointer2, "Move", "V"),
            (Icon::Frame, "Frame", "F"),
            (Icon::Square, "Rectangle", "R"),
            (Icon::Type, "Text", "T"),
        ];
        ui.horizontal(|ui| {
            for (icon, name, shortcut) in tools {
                let selected = self.tool == name;
                let response = icon_button(ui, &self.theme, icon, name, Some(shortcut), selected);
                if response.clicked() {
                    self.tool = name;
                }
            }
            ui.add_enabled_ui(false, |ui| {
                icon_button(ui, &self.theme, Icon::Trash2, "Delete", None, false);
            });
        });
    }
}

impl eframe::App for GalleryApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading("Widget gallery");
                let hint = "Use the mouse, or Tab, Space, Enter and the arrow keys.";
                ui.label(RichText::new(hint).color(self.theme.text_muted));

                section(ui, "Button", |ui| self.buttons(ui));
                section(ui, "Icon button", |ui| self.icon_buttons(ui));
            });
        });
    }
}

fn section(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    ui.add_space(space::L);
    ui.separator();
    ui.label(RichText::new(title).font(fonts::semibold(fonts::size::TITLE)));
    content(ui);
}
