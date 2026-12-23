//! Draws exported PDF files with hayro, and compares them with our own picture.

// Clippy only knows that functions marked #[test] are tests, not their helpers.
#![allow(clippy::unwrap_used)]

mod cases;

use std::collections::BTreeSet;

use cases::{cases, difference};
use draftnook_doc::{
    Color, Document, DocumentKind, ExportScale, Node, NodeKind, Parent, TextContent,
};
use draftnook_text::Fonts;
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Rect};
use hayro::{RenderSettings, render_pdf};

const SCALE: f64 = 2.0;

#[test]
fn pdf_files_look_like_the_canvas() {
    let mut failed = vec![];
    for case in cases() {
        let fonts = Fonts::new();
        let pages = [case.scene(&fonts)];
        let scale = ExportScale::Factor(1.0);
        let exported = draftnook_export::pdf(&pages, scale, &fonts).unwrap();
        let expected = draftnook_export::picture(&pages[0], SCALE).unwrap();
        // hayro draws on white paper.
        let expected = draftnook_render::on_color(&expected, Color::hex(0xFFFFFF)).unwrap();
        let pdf = Pdf::new(exported.bytes).unwrap();
        let settings = RenderSettings {
            // Would move the letters to whole pixels.
            hinting: false,
            glyph_caching: false,
            ..Default::default()
        };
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
    let fonts = Fonts::new();
    let pages: Vec<_> = cases().iter().map(|case| case.scene(&fonts)).collect();
    let scale = ExportScale::Factor(0.5);
    let bytes = draftnook_export::pdf(&pages, scale, &fonts).unwrap().bytes;
    // The same input gives the same file, so it can be kept in git.
    assert_eq!(
        bytes,
        draftnook_export::pdf(&pages, scale, &fonts).unwrap().bytes
    );
    let pdf = Pdf::new(bytes).unwrap();
    assert_eq!(pdf.pages().len(), pages.len());
    for (page, scene) in pdf.pages().iter().zip(&pages) {
        let size = scene.bounds().unwrap().size() * 0.5;
        let (width, height) = page.render_dimensions();
        assert!((size.width - f64::from(width)).abs() < 0.01);
        assert!((size.height - f64::from(height)).abs() < 0.01);
    }
}

/// Only collects the text.
#[derive(Default)]
struct Reader(String);

impl Device<'_> for Reader {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, _: DrawProps<'_>, _: &DrawMode) {
        for glyph in run.glyphs() {
            match glyph.as_unicode() {
                Some(BfString::Char(character)) => self.0.push(character),
                Some(BfString::String(text)) => self.0 += &text,
                None => {}
            }
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[test]
fn a_deck_has_a_page_for_each_slide_and_no_notes() {
    let mut deck = Document::of_kind(DocumentKind::Deck);
    deck.add_page("Page 1");
    for word in ["first", "second", "third"] {
        let mut slide = deck.new_slide().unwrap();
        slide.notes = "secret".to_owned();
        let slide = Parent::Node(deck.add_node(slide).unwrap());
        let area = Rect::new(100.0, 100.0, 900.0, 200.0);
        let text = NodeKind::Text(TextContent::new(word));
        let color = Color::hex(0);
        deck.add_node(Node::shape(slide, "Text", area, color, text));
    }
    let fonts = Fonts::new();
    let slides = deck.slides().into_iter();
    let scenes = slides.map(|slide| draftnook_scene::build_layers(&deck, &[slide], &fonts));
    let scenes: Vec<_> = scenes.collect();
    let exported = draftnook_export::pdf(&scenes, ExportScale::Factor(1.0), &fonts).unwrap();
    let pdf = Pdf::new(exported.bytes).unwrap();
    let words: Vec<_> = pdf.pages().iter().map(|page| read(&pdf, page)).collect();
    assert_eq!(words, ["first", "second", "third"]);
}

/// The text of a page.
fn read(pdf: &Pdf, page: &Page<'_>) -> String {
    let mut reader = Reader::default();
    let mut context = Context::new(
        Affine::IDENTITY,
        Rect::new(0.0, 0.0, 2000.0, 2000.0),
        &InterpreterCache::new(),
        pdf.xref(),
        InterpreterSettings::default(),
    );
    interpret_page(page, &mut context, &mut reader);
    reader.0
}

#[test]
fn text_can_be_found() {
    let fonts = Fonts::new();
    let cases = cases();
    let case = cases.iter().find(|case| case.name == "text").unwrap();
    let scale = ExportScale::Factor(1.0);
    let exported = draftnook_export::pdf(&[case.scene(&fonts)], scale, &fonts).unwrap();
    // The entire font has more than 800 KB.
    assert!(exported.bytes.len() < 60_000, "{}", exported.bytes.len());
    let pdf = Pdf::new(exported.bytes).unwrap();
    let text = read(&pdf, &pdf.pages()[0]);
    assert!(text.contains("Größe <b>"), "{text}");
}

#[test]
fn everything_that_changes_is_named() {
    let fonts = Fonts::new();
    let soft = ["blurred layers are pictures", "some shadows are pictures"];
    for case in cases() {
        let scale = ExportScale::Factor(1.0);
        let exported = draftnook_export::pdf(&[case.scene(&fonts)], scale, &fonts).unwrap();
        // The same as in SVG. In addition, PDF knows no blur.
        let mut expected = BTreeSet::from_iter(case.notes);
        if case.name == "soft effects" {
            expected.extend(soft);
        }
        assert_eq!(exported.notes, expected, "{}", case.name);
    }
}

/// Another resolution would make the shadows blurry, or the file large.
#[test]
fn pictures_have_two_pixels_for_each_unit() {
    let fonts = Fonts::new();
    let cases = cases();
    let case = cases.iter().find(|case| case.name == "glass").unwrap();
    let scale = ExportScale::Factor(1.0);
    let exported = draftnook_export::pdf(&[case.scene(&fonts)], scale, &fonts).unwrap();
    let text = String::from_utf8_lossy(&exported.bytes);
    // The glass is 40 x 30, and its blur reaches 9 units around it.
    assert!(text.contains("/Width 116"), "no such picture");
}
