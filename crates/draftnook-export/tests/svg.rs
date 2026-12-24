//! Draws exported SVG files with resvg, and compares them with our own picture.

// Clippy only knows that functions marked #[test] are tests, not their helpers.
#![allow(clippy::unwrap_used)]

mod cases;

use cases::{cases, difference};
use draftnook_export::Exported;
use draftnook_text::Fonts;
use resvg::{tiny_skia, usvg};

const SCALE: f64 = 2.0;

fn drawn(exported: &Exported, width: u32, height: u32) -> tiny_skia::Pixmap {
    let (options, resolvers) = (usvg::Options::default(), usvg::Resolvers::default());
    let tree = usvg::Tree::from_data(&exported.bytes, &options, &resolvers).unwrap();
    let mut picture = tiny_skia::Pixmap::new(width, height).unwrap();
    let zoom = tiny_skia::Transform::from_scale(SCALE as f32, SCALE as f32);
    resvg::render(&tree, zoom, &mut picture.as_mut());
    picture
}

#[test]
fn svg_files_look_like_the_canvas() {
    let mut failed = vec![];
    for case in cases() {
        let scene = case.scene(&Fonts::new());
        let exported = draftnook_export::svg(&scene, 1.0, false).unwrap();
        let name = case.name;
        let notes = Vec::from_iter(exported.notes.iter().copied());
        assert_eq!(notes, case.notes, "{name}");
        let expected = draftnook_export::picture(&scene, SCALE).unwrap();
        let actual = drawn(&exported, expected.width(), expected.height());
        let (most, count) = difference(&expected, actual.data(), actual.width());
        if count > case.different {
            let text = String::from_utf8(exported.bytes).unwrap();
            failed.push(format!("{name}: {count} pixels by up to {most}\n{text}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn a_name_is_only_a_name() {
    let mut case = cases().swap_remove(0);
    let id = case.document.pages()[0].children[0];
    let mut node = case.document.node(id).unwrap().clone();
    node.name = "</svg><b> & \"Größe\"".to_owned();
    case.document.add_node(node).unwrap();
    let exported = draftnook_export::svg(&case.scene(&Fonts::new()), 1.0, false).unwrap();
    let text = String::from_utf8(exported.bytes).unwrap();
    assert_eq!(text.matches("</svg>").count(), 1);
    assert!(text.contains("Größe"));
    usvg::Tree::from_str(
        &text,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .unwrap();
}

#[test]
fn text_can_stay_text() {
    let cases = cases();
    let case = cases.iter().find(|case| case.name == "text").unwrap();
    let exported = draftnook_export::svg(&case.scene(&Fonts::new()), 1.0, true).unwrap();
    let text = String::from_utf8(exported.bytes).unwrap();
    assert!(text.contains(">Größe &lt;b&gt;</tspan>"), "{text}");
    assert!(text.contains("font-family=\"'Inter', sans-serif\""));
    usvg::Tree::from_str(
        &text,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .unwrap();
}

#[test]
fn numbers_stay_tabular_as_text() {
    let cases = cases();
    let is_tabular = |name: &str| {
        let case = cases.iter().find(|case| case.name == name).unwrap();
        let exported = draftnook_export::svg(&case.scene(&Fonts::new()), 1.0, true).unwrap();
        let text = String::from_utf8(exported.bytes).unwrap();
        text.contains("style=\"font-variant-numeric: tabular-nums\"")
    };
    assert!(is_tabular("tabular numbers"));
    assert!(!is_tabular("text"));
}
