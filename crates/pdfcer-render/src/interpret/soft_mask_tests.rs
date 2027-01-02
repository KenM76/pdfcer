//! The soft mask's per-pixel passes against their plain definitions.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use tiny_skia::{Color, PixmapPaint, Transform};

/// Runs of one colour, then every alpha against a spread of colours.
fn group_buffer() -> Pixmap {
    let mut buf = Pixmap::new(256, 64).unwrap();
    for (i, px) in exact_over::pixels_mut(&mut buf).iter_mut().enumerate() {
        let (a, y) = ((i % 256) as u8, i / 256);
        let a = if y < 8 { (i / 90 * 51) as u8 } else { a };
        *px = [a, (usize::from(a) * y / 64) as u8, a / 3, a];
    }
    buf
}

#[test]
fn the_backdrop_composite_matches_drawing_over_a_filled_page() {
    for colour in [
        Color::BLACK,
        Color::WHITE,
        Color::from_rgba(0.2, 0.7, 0.4, 1.0).unwrap(),
    ] {
        let mut got = group_buffer();
        let mut want = Pixmap::new(got.width(), got.height()).unwrap();
        want.fill(colour);
        let paint = PixmapPaint::default();
        want.draw_pixmap(0, 0, got.as_ref(), &paint, Transform::identity(), None);
        composite_over_backdrop(&mut got, Some(colour));
        assert!(got.data() == want.data());
    }
}

#[test]
fn every_pixel_reduces_to_its_own_luminosity_or_alpha() {
    let buf = group_buffer();
    let invert: [u8; 256] = std::array::from_fn(|i| 255 - i as u8);
    for (luminosity, table) in [(true, None), (true, Some(&invert)), (false, Some(&invert))] {
        let mask = mask_from_buffer(&buf, luminosity, table).unwrap();
        for (i, px) in buf.pixels().iter().enumerate() {
            let a = f32::from(px.alpha()) / 255.0;
            let c = |v: u8| f32::from(v) / 255.0 / a;
            let v = if !luminosity || a == 0.0 {
                a
            } else {
                let blue = 0.11 * c(px.blue());
                0.30_f32.mul_add(c(px.red()), 0.59_f32.mul_add(c(px.green()), blue))
            };
            let q = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            assert_eq!(
                mask.data()[i],
                table.map_or(q, |t| t[usize::from(q)]),
                "{i}"
            );
        }
    }
}
