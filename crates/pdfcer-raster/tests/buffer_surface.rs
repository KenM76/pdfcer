//! Out-of-crate checks: the surface a renderer other than pdfcer-render
//! builds on, used only through its public API.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_color::color::CmykIntent;
use pdfcer_raster::cmyk_buffer::CmykBuffer;
use pdfcer_raster::process::{cmyk_to_rgb, rgb_to_cmyk};

#[test]
fn an_empty_region_reads_back_as_white_paper() {
    let buf = CmykBuffer::new(3, 2, CmykIntent::default(), None).expect("tiny region fits");
    assert_eq!((buf.width(), buf.height()), (3, 2));
    let pm = buf.to_srgb_over_white().expect("pixmap");
    for p in pm.pixels() {
        assert_eq!(
            (p.red(), p.green(), p.blue(), p.alpha()),
            (255, 255, 255, 255)
        );
    }
}

#[test]
fn a_zero_ceiling_refuses_rather_than_allocates() {
    assert!(CmykBuffer::new(1, 1, CmykIntent::default(), Some(0)).is_none());
}

#[test]
fn the_process_pair_round_trips() {
    for rgb in [(0.2_f32, 0.5, 0.9), (1.0, 1.0, 1.0), (0.0, 0.0, 0.0)] {
        let (r, g, b) = cmyk_to_rgb(rgb_to_cmyk(rgb.0, rgb.1, rgb.2));
        assert!((r - rgb.0).abs() < 1e-5 && (g - rgb.1).abs() < 1e-5 && (b - rgb.2).abs() < 1e-5);
    }
}
