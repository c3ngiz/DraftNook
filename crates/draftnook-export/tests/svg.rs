//! Draws exported SVG files with resvg, and compares them with our own picture.

// Clippy only knows that functions marked #[test] are tests, not their helpers.
#![allow(clippy::unwrap_used)]

mod cases;

use cases::{Case, cases};
use draftnook_export::Exported;
use draftnook_scene::{Scene, build_layers};
use draftnook_text::Fonts;
use resvg::{tiny_skia, usvg};

const SCALE: f64 = 2.0;

fn scene(case: &Case) -> Scene {
    let layers = &case.document.pages()[0].children;
    build_layers(&case.document, layers, &Fonts::new())
}

/// Edges are smoothed in 16 steps. Numbers with three decimals move them by up to three.
const EDGE: u8 = 48;

/// How much a channel of a pixel differs at most, and how many pixels differ visibly.
fn difference(scene: &Scene, exported: &Exported) -> (u8, usize) {
    let expected = draftnook_export::picture(scene, SCALE).unwrap();
    let tree = usvg::Tree::from_data(
        &exported.bytes,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .unwrap();
    let mut actual = tiny_skia::Pixmap::new(expected.width(), expected.height()).unwrap();
    let zoom = tiny_skia::Transform::from_scale(SCALE as f32, SCALE as f32);
    resvg::render(&tree, zoom, &mut actual.as_mut());
    let pairs = expected.data().chunks(4).zip(actual.data().chunks(4));
    let differences = pairs.map(|(a, b)| {
        let channels = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
        channels.max().unwrap()
    });
    let differences: Vec<_> = differences.collect();
    let visible = differences.iter().filter(|difference| **difference > EDGE);
    (*differences.iter().max().unwrap(), visible.count())
}

#[test]
fn svg_files_look_like_the_canvas() {
    let mut failed = vec![];
    for case in cases() {
        let scene = scene(&case);
        let exported = draftnook_export::svg(&scene, 1.0, false).unwrap();
        let name = case.name;
        let notes = Vec::from_iter(exported.notes.iter().copied());
        assert_eq!(notes, case.notes, "{name}");
        let (most, count) = difference(&scene, &exported);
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
    let exported = draftnook_export::svg(&scene(&case), 1.0, false).unwrap();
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
    let exported = draftnook_export::svg(&scene(case), 1.0, true).unwrap();
    let text = String::from_utf8(exported.bytes).unwrap();
    assert!(text.contains(">Größe &lt;b&gt;</tspan>"), "{text}");
    assert!(text.contains("font-family=\"Inter\""));
    usvg::Tree::from_str(
        &text,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .unwrap();
}
