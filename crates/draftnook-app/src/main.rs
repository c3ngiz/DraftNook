//! The DraftNook desktop app: opens the window and wires the other crates together.

// Release builds open without an extra console window. Debug builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents;
mod ago;
mod assets;
mod board;
mod canvas;
mod deleting;
mod dev_panel;
mod editor_view;
mod exporter;
mod eyedropper;
mod font_preview;
mod frame_names;
mod gallery;
mod grid_handles;
mod handoff;
mod importer;
mod inspector;
mod layer_tree;
mod libraries_dialog;
mod library_screen;
mod menus;
mod missing_fonts;
mod overlay;
mod page_list;
mod present;
mod previews;
mod publish_dialog;
mod renaming_dialog;
mod renderer;
mod rulers;
mod saver;
mod settings;
mod settings_dialog;
mod shortcuts;
mod shortcuts_dialog;
mod simplify_dialog;
mod slide_list;
mod slideshow;
mod thumbnails;
mod tokens_dialog;
mod tools;
mod typing;
mod updates_dialog;
mod variables_screen;

use std::path::PathBuf;

use draftnook_doc::{Document, sample};
use draftnook_ui::tokens;
use eframe::egui;

use editor_view::EditorApp;
use gallery::GalleryApp;

fn main() -> eframe::Result {
    let has_flag = |flag: &str| std::env::args().any(|argument| argument == flag);
    let show_gallery = has_flag("--gallery");
    let many_layers = has_flag("--many-layers");
    // Not as text, because the name of a file can contain characters that are not valid.
    let path = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|path| !path.as_os_str().as_encoded_bytes().starts_with(b"--"));
    let title = if show_gallery {
        "DraftNook widget gallery"
    } else {
        "DraftNook"
    };
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"));
    let icon = icon.expect("the icon is a valid picture");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 600.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |creation_context| {
            let ctx = &creation_context.egui_ctx;
            draftnook_ui::apply(ctx, &tokens::DARK, draftnook_text::INTER);
            // egui would use Ctrl+0 for the size of its texts. Here it zooms the canvas.
            ctx.options_mut(|options| options.zoom_with_keyboard = false);
            Ok(if show_gallery {
                Box::new(GalleryApp::new(tokens::DARK))
            } else {
                let document = if many_layers {
                    sample::cards(1000)
                } else {
                    Document::new()
                };
                let mut app = EditorApp::new(ctx, tokens::DARK, document);
                app.load_fonts(ctx);
                if let Some(folder) = recovery_folder() {
                    app.start_recovery(&folder);
                }
                if let Some(settings) = settings::Settings::path() {
                    app.start_library(ctx, settings);
                }
                if let Some(path) = path {
                    app.open(path);
                } else if many_layers {
                    app.close_library();
                }
                Box::new(app)
            })
        }),
    )
}

fn recovery_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(folder.join("DraftNook").join("recovery"))
}
