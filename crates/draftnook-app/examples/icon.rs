//! Draws the icon of the app with DraftNook's own renderer: a layer in the corner of a frame.
//!
//! Run it with `cargo run -p draftnook-app --example icon`. It replaces both files in `assets`.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use draftnook_doc::kurbo::Rect;
use draftnook_doc::{Color, Document, Node, Parent};
use draftnook_text::Fonts;

const SIZE: f64 = 256.0;
const PIXELS: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

/// Corners, color, and the radii from the top left one clockwise. All corners are multiples
/// of 16, so the smallest icon has sharp edges.
const SHAPES: [([f64; 4], u32, [f64; 4]); 4] = [
    ([0.0, 0.0, SIZE, SIZE], 0x242321, [56.0; 4]),
    ([48.0, 48.0, 208.0, 80.0], 0xF2A33A, [12.0, 12.0, 12.0, 0.0]),
    ([48.0, 48.0, 80.0, 208.0], 0xF2A33A, [12.0, 0.0, 12.0, 12.0]),
    ([96.0, 96.0, 208.0, 208.0], 0xF2F0EC, [12.0; 4]),
];

fn main() {
    let mut document = Document::new();
    let page = document.add_page("Icon");
    for ([left, top, right, bottom], color, radii) in SHAPES {
        let rect = Rect::new(left, top, right, bottom);
        let mut shape = Node::rectangle(Parent::Page(page), "Shape", rect, Color::hex(color));
        shape.corner_radii = radii;
        document.add_node(shape);
    }
    let scene = draftnook_scene::build(&document, page, &Fonts::new());
    let pictures =
        PIXELS.map(|size| draftnook_export::png(&scene, f64::from(size) / SIZE).unwrap());
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    std::fs::write(folder.join("icon.png"), pictures.last().unwrap()).unwrap();
    std::fs::write(folder.join("icon.ico"), ico(&pictures)).unwrap();
}

/// An `.ico` file is a list of sizes and places, followed by the pictures.
fn ico(pictures: &[Vec<u8>]) -> Vec<u8> {
    let count = u16::try_from(pictures.len()).unwrap();
    let mut file = [0, 1, count].map(u16::to_le_bytes).concat();
    let mut place = 6 + 16 * u32::from(count);
    for (picture, size) in pictures.iter().zip(PIXELS) {
        // One byte for each side, where 0 stands for 256.
        let side = u8::try_from(size).unwrap_or(0);
        file.extend([side, side, 0, 0]);
        // One plane with 32 bits for each pixel.
        file.extend([1, 32].map(u16::to_le_bytes).concat());
        let length = u32::try_from(picture.len()).unwrap();
        file.extend([length, place].map(u32::to_le_bytes).concat());
        place += length;
    }
    file.extend(pictures.concat());
    file
}
