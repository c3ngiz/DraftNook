//! Draws small SVG files with DraftNook and with resvg, and compares both pictures.

// Clippy only knows that functions marked #[test] are tests, not their helpers.
#![allow(clippy::unwrap_used)]

use draftnook_doc::kurbo::Affine;
use draftnook_text::Fonts;
use resvg::{tiny_skia, usvg};

/// Icons are drawn at four times their size.
const ZOOM: f32 = 4.0;

/// Drawn in the style of the Lucide icons, together with some other parts of SVG.
const ICONS: &[(&str, &str)] = &[
    ("lines", r#"<path d="M4 6h16M4 12h16M4 18h10"/>"#),
    (
        "search",
        r#"<circle cx="11" cy="11" r="7"/><path d="m21 21-5-5"/>"#,
    ),
    (
        "card",
        r#"<rect x="3" y="5" width="18" height="14" rx="3"/><line x1="3" y1="10" x2="21" y2="10"/>"#,
    ),
    ("check", r#"<polyline points="20 6 9 17 4 12"/>"#),
    (
        "house",
        r#"<path d="M4 21v-11l8-7 8 7v11z"/><path d="M9 21v-6a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v6"/>"#,
    ),
    (
        "eye",
        r#"<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3" fill="currentColor"/>"#,
    ),
    (
        "star",
        r##"<polygon points="12 2 15 9 22 9.5 17 14.5 18.500 22 12 18 5.500 22 7 14.500 2 9.500 9 9" fill="#F2A33A" stroke-linejoin="miter"/>"##,
    ),
    (
        "ring",
        r##"<path fill="#7C3AED" stroke="none" fill-rule="evenodd" d="M2 2h20v20h-20zM7 7h10v10h-10z"/>"##,
    ),
    (
        "turned",
        r##"<g transform="rotate(30 12 12) scale(.8)"><ellipse cx="15" cy="15" rx="9" ry="4" fill="teal" fill-opacity=".5"/></g>"##,
    ),
    (
        "styled",
        r##"<style>.dot { fill: crimson; stroke: none }</style><defs><circle id="d" class="dot" r="2"/></defs><use href="#d" x="6" y="12"/><use href="#d" x="12" y="12"/><use href="#d" x="18" y="12"/>"##,
    ),
];

/// With tolerance for another order of the calculations: how much a channel may differ.
const PICTURES: &[(&str, u8, &str)] = &[
    (
        "linear gradient",
        16,
        r##"<linearGradient id="a" gradientTransform="rotate(30)"><stop stop-color="#7C3AED"/><stop offset=".6" stop-color="#F2A33A"/><stop offset="1" stop-color="teal" stop-opacity=".3"/></linearGradient><rect x="2" y="4" width="20" height="12" fill="url(#a)" stroke="none"/>"##,
    ),
    (
        "blur and shadow",
        16,
        r##"<filter id="b" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="1"/></filter><filter id="s" x="-50%" y="-50%" width="200%" height="200%"><feDropShadow dx="1" dy="1" stdDeviation="1" flood-color="#7C3AED"/></filter><rect x="4" y="4" width="6" height="6" fill="teal" stroke="none" filter="url(#b)"/><rect x="12" y="12" width="6" height="6" fill="#F2A33A" stroke="none" filter="url(#s)"/>"##,
    ),
    (
        "radial gradient",
        16,
        r##"<radialGradient id="a" gradientUnits="userSpaceOnUse" cx="10" cy="8" r="9"><stop stop-color="white"/><stop offset="1" stop-color="#7C3AED"/></radialGradient><g transform="scale(1 1.2)"><rect x="2" y="4" width="20" height="12" fill="url(#a)" stroke="none"/></g>"##,
    ),
    (
        "transparent group",
        16,
        r##"<g opacity=".5" stroke="none"><circle cx="9" cy="12" r="6" fill="red"/><g opacity=".5"><circle cx="15" cy="12" r="6" fill="blue"/></g></g>"##,
    ),
    // Without curves: tiny-skia draws them a little differently at the edge of a picture,
    // and we cut in another picture than resvg.
    (
        "clip",
        16,
        r##"<clipPath id="a"><rect x="4" y="4" width="10" height="16"/></clipPath><g clip-path="url(#a)" transform="translate(2 1)" stroke="none"><path d="M0 0h20l-6 20z" fill="teal"/></g>"##,
    ),
    (
        "image",
        16,
        r##"<image x="4" y="6" width="16" height="12" preserveAspectRatio="none" href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="/>"##,
    ),
    (
        "round clip path",
        // Two steps of the smoothing, at the edges of the curves.
        32,
        r##"<clipPath id="c" transform="translate(1 1)"><circle cx="8" cy="9" r="7"/><circle cx="15" cy="13" r="6"/></clipPath><g clip-path="url(#c)" transform="scale(1.1)" opacity=".7"><path d="M2 2h18v9H2z" fill="red"/><path d="M4 8h16v12H4z" fill="blue"/></g>"##,
    ),
    (
        "brightness mask",
        20,
        r##"<mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24"><path d="M0 0h24v24H0z" fill="white"/><circle cx="12" cy="12" r="6" fill="#808080"/></mask><path d="M2 2h20v20H2z" fill="green" mask="url(#m)"/>"##,
    ),
    (
        "alpha mask with a clip path",
        32,
        r##"<clipPath id="c"><circle cx="9" cy="12" r="8"/></clipPath><mask id="m" mask-type="alpha" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24"><circle cx="15" cy="12" r="8" fill-opacity=".5"/></mask><path d="M2 2h20v20H2z" fill="green" mask="url(#m)" clip-path="url(#c)"/>"##,
    ),
    (
        "blend modes",
        16,
        r##"<g stroke="none"><path d="M2 2h20v20H2z" fill="#F2A33A"/><g style="mix-blend-mode:multiply"><path d="M4 4h8v8H4z" fill="teal"/></g><path d="M12 12h8v8h-8z" fill="teal" style="mix-blend-mode:difference"/></g>"##,
    ),
];

fn icon(content: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{content}</svg>"#
    )
}

fn expected(svg: &str) -> tiny_skia::Pixmap {
    let (options, resolvers) = (usvg::Options::default(), usvg::Resolvers::default());
    let tree = usvg::Tree::from_str(svg, &options, &resolvers).unwrap();
    let side = |length: f32| (length * ZOOM) as u32;
    let size = tree.size();
    let mut pixmap = tiny_skia::Pixmap::new(side(size.width()), side(size.height())).unwrap();
    let zoom = tiny_skia::Transform::from_scale(ZOOM, ZOOM);
    resvg::render(&tree, zoom, &mut pixmap.as_mut());
    pixmap
}

/// How much the channels of our picture and of the one from resvg differ at most.
fn difference(name: &str, content: &str) -> u8 {
    let svg = icon(content);
    let import = draftnook_import::read(name, svg.clone().into_bytes()).unwrap();
    assert!(import.unsupported.is_empty(), "{name}");
    let document = import.document;
    let scene = draftnook_scene::build(&document, document.pages()[0].id, &Fonts::new());
    let expected = expected(&svg);
    let zoom = Affine::scale(ZOOM.into());
    let (width, height) = (expected.width(), expected.height());
    let actual = draftnook_render::render(&scene, zoom, width, height).unwrap();
    let pairs = actual.data().iter().zip(expected.data());
    pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

#[test]
fn icons_look_as_in_resvg() {
    for (name, content) in ICONS {
        // One step of the 16 with which tiny-skia smooths edges. Points are rounded in
        // another order here than in resvg.
        let difference = difference(name, content);
        assert!(difference <= 16, "{name} differs by {difference}");
    }
}

#[test]
fn pictures_look_as_in_resvg() {
    for (name, limit, content) in PICTURES {
        let difference = difference(name, content);
        assert!(difference <= *limit, "{name} differs by {difference}");
    }
}
