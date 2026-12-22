//! The DraftNook desktop app: opens the window and wires the other crates together.

// Release builds open without an extra console window. Debug builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gallery;

use draftnook_ui::tokens;
use eframe::egui;

use gallery::GalleryApp;

fn main() -> eframe::Result {
    let show_gallery = std::env::args().any(|argument| argument == "--gallery");
    let title = if show_gallery {
        "DraftNook widget gallery"
    } else {
        "DraftNook"
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |creation_context| {
            draftnook_ui::apply(&creation_context.egui_ctx, &tokens::DARK);
            Ok(if show_gallery {
                Box::new(GalleryApp::new(tokens::DARK))
            } else {
                Box::new(DraftNookApp)
            })
        }),
    )
}

/// Everything the running app remembers. Empty until there is something to remember.
struct DraftNookApp;

impl eframe::App for DraftNookApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |_ui| {});
    }
}
