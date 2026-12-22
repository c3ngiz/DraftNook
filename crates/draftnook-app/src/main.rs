//! The DraftNook desktop app: opens the window and wires the other crates together.

// Release builds open without an extra console window. Debug builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use draftnook_ui::{Icon, fonts, icon, tokens};
use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "DraftNook",
        options,
        Box::new(|creation_context| {
            draftnook_ui::apply(&creation_context.egui_ctx, &tokens::DARK);
            Ok(Box::new(DraftNookApp))
        }),
    )
}

/// Everything the running app remembers. Empty until there is something to remember.
struct DraftNookApp;

impl eframe::App for DraftNookApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("DraftNook");
            ui.horizontal(|ui| {
                for symbol in [Icon::Frame, Icon::Square, Icon::Type] {
                    ui.label(icon(symbol, fonts::size::ICON));
                }
                ui.label("Größe ändern");
            });
        });
    }
}
