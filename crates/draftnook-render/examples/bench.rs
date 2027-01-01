//! Measures how long one picture takes: 1,000 layers at 2560x1440.
//!
//! `cargo run --release -p draftnook-render --example bench`
//!
//! Only the release build says something about speed.

use std::hint::black_box;
use std::time::Instant;

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{
    Blur, Color, Document, Effect, EffectKind, Glass, Node, Parent, Shadow, TextContent,
    home_screens, sample,
};

const RUNS: usize = 15;
const WIDTH: u32 = 2560;
const HEIGHT: u32 = 1440;

fn main() {
    cards("1,000 layers", sample::cards(1000));
    cards("200 cards with shadows", shadows());
    cards("50 blurred and 20 glass layers", glass());
    layouts();
}

fn layouts() {
    let fonts = draftnook_text::Fonts::new();
    let measure_text = |text: &TextContent| fonts.layout(text, Size::ZERO).size;
    let document = home_screens(28, measure_text);
    let screens = document.pages()[0].children.iter();
    let layers: usize = screens.map(|id| document.with_descendants(*id).len()).sum();
    println!("{layers} layers in auto layouts");
    measure("Calculate the layout", || {
        draftnook_scene::laid_out(&document, &fonts)
    });
}

fn shadows() -> Document {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    for index in 0..200 {
        let origin = Point::new(f64::from(index % 20) * 128.0, f64::from(index / 20) * 144.0);
        let rect = Rect::from_origin_size(origin, (100.0, 116.0));
        let mut card = Node::rectangle(page, "Card", rect, Color::hex(0xFFFFFF));
        // Different sizes, or else they would all use the same result.
        card.size.width -= f64::from(index) / 10.0;
        card.corner_radii = [12.0; 4];
        card.effects = vec![Effect::new(EffectKind::DropShadow(Shadow {
            offset: Vec2::new(0.0, 4.0),
            blur: 24.0,
            spread: 0.0,
            color: Color::hex(0).with_alpha(0.25),
        }))];
        document.add_node(card);
    }
    document
}

/// On 1,000 layers, so that there is something behind them.
fn glass() -> Document {
    let mut document = sample::cards(1000);
    let page = Parent::Page(document.pages()[0].id);
    let blurred = EffectKind::BackgroundBlur(Blur::new(24.0));
    let glass = EffectKind::Glass(Glass {
        blur: Blur::new(4.0),
        depth: 16.0,
        strength: 0.8,
        angle: -45.0,
    });
    for index in 0..70 {
        let origin = Point::new(f64::from(index % 10) * 250.0, f64::from(index / 10) * 200.0);
        let rect = Rect::from_origin_size(origin, (200.0, 150.0));
        let color = Color::hex(0xFFFFFF).with_alpha(0.2);
        let mut pane = Node::rectangle(page, "Pane", rect, color);
        pane.corner_radii = [20.0; 4];
        pane.effects = vec![Effect::new(if index < 50 {
            blurred.clone()
        } else {
            glass.clone()
        })];
        document.add_node(pane);
    }
    document
}

fn cards(name: &str, document: Document) {
    println!("{name}");
    let page = document.pages()[0].id;
    let fonts = draftnook_text::Fonts::new();
    let scene = draftnook_scene::build(&document, page, &fonts);
    let Some(bounds) = scene.bounds() else {
        return;
    };
    // Every layer is visible, which is the most work.
    let zoom = (f64::from(WIDTH) / bounds.width()).min(f64::from(HEIGHT) / bounds.height());
    let view = Affine::scale(zoom);

    let start = Instant::now();
    black_box(draftnook_render::render(&scene, view, WIDTH, HEIGHT));
    let first = start.elapsed().as_secs_f64() * 1000.0;
    println!("Draw it for the first time: {first:.2} ms");
    measure("Build the scene", || {
        draftnook_scene::build(&document, page, &fonts)
    });
    measure("Draw the picture", || {
        draftnook_render::render(&scene, view, WIDTH, HEIGHT)
    });
}

/// Prints the median: one slow run, for example because of another program, does not
/// change it. The average would move.
fn measure<T>(name: &str, work: impl Fn() -> T) {
    let mut times: Vec<f64> = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            // Without black_box the compiler could skip work with an unused result.
            black_box(work());
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{name}: {:.2} ms (from {:.2} to {:.2})",
        times[RUNS / 2],
        times[0],
        times[RUNS - 1]
    );
}
