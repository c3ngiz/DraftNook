//! Measures how long one picture takes: 1,000 layers at 2560x1440.
//!
//! `cargo run --release -p draftnook-render --example bench`
//!
//! Only the release build says something about speed.

use std::hint::black_box;
use std::time::Instant;

use draftnook_doc::kurbo::Affine;
use draftnook_doc::sample;

const RUNS: usize = 15;
const WIDTH: u32 = 2560;
const HEIGHT: u32 = 1440;

fn main() {
    let document = sample::cards(1000);
    let page = document.pages()[0].id;
    let fonts = draftnook_text::Fonts::new();
    let scene = draftnook_scene::build(&document, page, &fonts);
    let Some(bounds) = scene.bounds() else {
        return;
    };
    // Every layer is visible, which is the most work.
    let zoom = (f64::from(WIDTH) / bounds.width()).min(f64::from(HEIGHT) / bounds.height());
    let view = Affine::scale(zoom);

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
