//! The DraftNook desktop app: opens the window and wires the other crates together.

// Release builds open without an extra console window. Debug builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod editor_view;
mod frame_names;
mod gallery;
mod layer_tree;
mod overlay;
mod page_list;
mod renderer;
mod shortcuts;

use draftnook_doc::sample;
use draftnook_ui::tokens;
use eframe::egui;

use editor_view::EditorApp;
use gallery::GalleryApp;

fn main() -> eframe::Result {
    let has_flag = |flag: &str| std::env::args().any(|argument| argument == flag);
    let show_gallery = has_flag("--gallery");
    // There is nothing to open yet, so the app starts with made-up content.
    let layers = if has_flag("--many-layers") { 1000 } else { 60 };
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
            let ctx = &creation_context.egui_ctx;
            draftnook_ui::apply(ctx, &tokens::DARK);
            // egui would use Ctrl+0 for the size of its texts. Here it zooms the canvas.
            ctx.options_mut(|options| options.zoom_with_keyboard = false);
            Ok(if show_gallery {
                Box::new(GalleryApp::new(tokens::DARK))
            } else {
                Box::new(EditorApp::new(ctx, tokens::DARK, sample::cards(layers)))
            })
        }),
    )
}
