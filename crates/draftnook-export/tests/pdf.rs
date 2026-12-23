//! Draws exported PDF files with hayro, and compares them with our own picture.

// Clippy only knows that functions marked #[test] are tests, not their helpers.
#![allow(clippy::unwrap_used)]

mod cases;

use cases::{Case, cases, difference};
use draftnook_doc::{Color, ExportScale};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::{RenderSettings, render_pdf};

const SCALE: f64 = 2.0;

#[test]
fn pdf_files_look_like_the_canvas() {
    let mut failed = vec![];
    for case in cases() {
        let pages = [case.scene()];
        let exported = draftnook_export::pdf(&pages, ExportScale::Factor(1.0)).unwrap();
        let expected = draftnook_export::picture(&pages[0], SCALE).unwrap();
        // hayro draws on white paper.
        let expected = draftnook_render::on_color(&expected, Color::hex(0xFFFFFF)).unwrap();
        let pdf = Pdf::new(exported.bytes).unwrap();
        let settings = RenderSettings::default();
        let interpreter = InterpreterSettings::default();
        let pictures = render_pdf(&pdf, SCALE as f32, interpreter, &settings, None).unwrap();
        let actual = &pictures[0];
        let name = case.name;
        let width = actual.width().into();
        let (most, count) = difference(&expected, actual.data_as_u8_slice(), width);
        // hayro smooths edges in finer steps.
        if count > case.different + 20 {
            failed.push(format!("{name}: {count} pixels by up to {most}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn every_scene_has_a_page_in_its_size() {
    let pages: Vec<_> = cases().iter().map(Case::scene).collect();
    let scale = ExportScale::Factor(0.5);
    let bytes = draftnook_export::pdf(&pages, scale).unwrap().bytes;
    // The same input gives the same file, so it can be kept in git.
    assert_eq!(bytes, draftnook_export::pdf(&pages, scale).unwrap().bytes);
    let pdf = Pdf::new(bytes).unwrap();
    assert_eq!(pdf.pages().len(), pages.len());
    for (page, scene) in pdf.pages().iter().zip(&pages) {
        let size = scene.bounds().unwrap().size() * 0.5;
        let (width, height) = page.render_dimensions();
        assert!((size.width - f64::from(width)).abs() < 0.01);
        assert!((size.height - f64::from(height)).abs() < 0.01);
    }
}
