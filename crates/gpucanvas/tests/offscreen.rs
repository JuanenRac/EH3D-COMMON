// =============================================================================
// EH3D-COMMON - crates/gpucanvas/tests/offscreen.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The canvas drawn into a picture, with the pixels read back. Without a graphics adapter the tests say so and
//! end; with `EH3D_GPU_REQUIRED=1` (the CI) a computer without one is a failure.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use eh3d_gpucanvas::offscreen::Offscreen;
use eh3d_gpucanvas::{Canvas, View};

const BLACK: [u8; 4] = [0, 0, 0, 255];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// The one card of this program, and one test at a time on it.
///
/// The tests run in parallel threads. A card for each of them means as many graphics drivers started, used and
/// closed at the same time, and the software cards of Linux (Mesa) crash now and then when that happens: the
/// program ends with SIGSEGV before any test reports. So the card is made once, is never closed, and the
/// tests take turns.
fn card() -> Option<MutexGuard<'static, Offscreen>> {
    static CARD: OnceLock<Result<Mutex<Offscreen>, String>> = OnceLock::new();
    match CARD.get_or_init(|| Offscreen::new().map(Mutex::new)) {
        // a test that failed with the card in hand does not take it from the others: each one uploads its drawing
        Ok(card) => Some(card.lock().unwrap_or_else(PoisonError::into_inner)),
        Err(reason) => {
            assert!(
                std::env::var("EH3D_GPU_REQUIRED").as_deref() != Ok("1"),
                "no graphics adapter: {reason}"
            );
            eprintln!("no graphics adapter, nothing drawn: {reason}");
            None
        }
    }
}

/// 100 x 100 pixels that show from -10 to 10 mm in both directions around (500, 500).
fn view(pixels_per_point: f32) -> View {
    View {
        centre: [500.0, 500.0],
        scale: 5.0,
        size: [100.0, 100.0],
        pixels_per_point,
    }
}

fn at(x: f64, y: f64) -> [f64; 2] {
    [500.0 + x, 500.0 + y]
}

#[test]
fn every_kind_is_drawn_where_it_was_put_and_in_the_order_given() {
    let Some(mut card) = card() else {
        return;
    };
    let mut canvas = Canvas::new([500.0, 500.0]);
    // a line across the upper half, a disc at the lower left, a ring at the lower right, a triangle at the top
    canvas.line(at(-8.0, 4.0), at(8.0, 4.0), 1.0, 1.0, RED);
    canvas.disc(at(-5.0, -5.0), 2.0, 1.0, GREEN);
    canvas.ring(at(5.0, -5.0), 3.0, 0.8, 1.0, BLUE);
    canvas.triangle(at(-2.0, 7.0), at(2.0, 7.0), at(0.0, 10.0), GREEN);
    // over the line: what comes later covers what came before
    canvas.disc(at(0.0, 4.0), 1.0, 1.0, BLUE);
    assert_eq!(card.upload(&canvas), 0);
    let picture = card.render(&view(1.0), BLACK).expect("picture");
    assert_eq!((picture.width, picture.height), (100, 100));
    // pixel = (50 + 5 x, 50 - 5 y)
    let px = |x: f64, y: f64| {
        picture
            .pixel((50.0 + 5.0 * x) as u32, (50.0 - 5.0 * y) as u32)
            .expect("inside")
    };
    assert_eq!(px(-4.0, 4.0), RED);
    assert_eq!(px(0.0, 4.0), BLUE);
    assert_eq!(px(-5.0, -5.0), GREEN);
    // the ring: painted on its border, empty in its middle
    assert_eq!(px(8.0, -5.0), BLUE);
    assert_eq!(px(5.0, -5.0), BLACK);
    assert_eq!(px(0.0, 8.0), GREEN);
    assert_eq!(px(0.0, -1.0), BLACK);
}

#[test]
fn a_thin_line_keeps_its_smallest_width_and_the_pixels_per_point_enlarge_the_picture() {
    let Some(mut card) = card() else {
        return;
    };
    let mut canvas = Canvas::new([500.0, 500.0]);
    canvas.line(at(-8.0, 0.0), at(8.0, 0.0), 0.0, 4.0, RED);
    card.upload(&canvas);
    let picture = card.render(&view(2.0), BLACK).expect("picture");
    assert_eq!((picture.width, picture.height), (200, 200));
    // 4 points are 8 pixels: the line reaches 4 pixels from its middle row
    assert_eq!(picture.pixel(100, 102), Some(RED));
    assert_eq!(picture.pixel(100, 110), Some(BLACK));
}

#[test]
fn a_drawing_can_be_replaced_and_emptied_and_the_frames_are_timed() {
    let Some(mut card) = card() else {
        return;
    };
    let mut canvas = Canvas::new([500.0, 500.0]);
    for i in 0..5000 {
        canvas.disc(at(f64::from(i % 20) - 10.0, 0.0), 0.5, 1.0, RED);
    }
    card.upload(&canvas);
    let times = card
        .frame_times(&[view(1.0); 5], BLACK)
        .expect("frame times");
    assert_eq!(times.len(), 5);
    assert!(times.iter().all(|t| *t >= 0.0));
    card.upload(&Canvas::new([500.0, 500.0]));
    let picture = card.render(&view(1.0), BLACK).expect("picture");
    assert!(picture.rgba.chunks(4).all(|p| p == BLACK));
}
