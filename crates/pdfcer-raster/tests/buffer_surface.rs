//! Out-of-crate checks: the surface a renderer other than pdfcer-render
//! builds on, used only through its public API.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_color::color::CmykIntent;
use pdfcer_ink::overprint::ComponentRule;
use pdfcer_raster::cmyk_buffer::CmykBuffer;
use pdfcer_raster::compositor::{Blend, MAX_SPOTS};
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

const BLACK_ONLY: [ComponentRule; 4] = [
    ComponentRule::Backdrop,
    ComponentRule::Backdrop,
    ComponentRule::Backdrop,
    ComponentRule::Source,
];

/// A 2x1 buffer of opaque 60 % cyan.
fn cyan_ground() -> (CmykBuffer, tiny_skia::Mask) {
    let mut mask = tiny_skia::Mask::new(2, 1).expect("mask");
    mask.data_mut().fill(255);
    let mut buf = CmykBuffer::new(2, 1, CmykIntent::default(), None).expect("fits");
    let cyan = [0.6, 0.0, 0.0, 0.0];
    buf.composite_mask(
        &mask,
        (0, 0, 2, 1),
        cyan,
        [0.0; MAX_SPOTS],
        1.0,
        Blend::Normal,
    );
    (buf, mask)
}

/// `paint` run in a knockout group over the cyan ground, composited back.
fn through_knockout(paint: impl Fn(&mut CmykBuffer)) -> [f32; 4] {
    let (mut page, _) = cyan_ground();
    let mut group = CmykBuffer::new(2, 1, CmykIntent::default(), None)
        .and_then(|b| b.into_knockout(&page))
        .expect("group fits");
    paint(&mut group);
    page.composite_buffer(&group.finish_knockout(), 1.0, Blend::Normal);
    page.pixel(0).c
}

fn assert_tints(got: [f32; 4], want: [f32; 4]) {
    for (g, w) in got.iter().zip(&want) {
        assert!((g - w).abs() < 1e-5, "got {got:?}, want {want:?}");
    }
}

/// An overprinted paint inside a knockout group lands as it does outside
/// one: the colorants it names take its tint, the rest keep the ground
/// (ISO 32000-2 Table 149), through both overprint entry points.
#[test]
fn an_overprint_in_a_knockout_group_lands() {
    let (_, mask) = cyan_ground();
    let black = [0.0, 0.0, 0.0, 1.0];
    let flat = through_knockout(|g| {
        g.composite_overprint(
            &mask,
            (0, 0, 2, 1),
            BLACK_ONLY,
            black,
            [None; MAX_SPOTS],
            0.5,
        );
    });
    assert_tints(flat, [0.6, 0.0, 0.0, 0.5]);
    let varying = through_knockout(|g| {
        g.composite_overprint_varying((0, 0, 2, 1), BLACK_ONLY, 0.5, |_, _| Some((black, 1.0)));
    });
    assert_tints(varying, [0.6, 0.0, 0.0, 0.5]);
}

/// A later overprinted element of a knockout group replaces an earlier one
/// rather than adding to it (§11.4.6).
#[test]
fn a_later_overprint_knocks_out_an_earlier_one() {
    let (_, mask) = cyan_ground();
    let got = through_knockout(|g| {
        for k in [1.0, 0.2] {
            let tint = [0.0, 0.0, 0.0, k];
            g.composite_overprint(
                &mask,
                (0, 0, 2, 1),
                BLACK_ONLY,
                tint,
                [None; MAX_SPOTS],
                1.0,
            );
        }
    });
    assert_tints(got, [0.6, 0.0, 0.0, 0.2]);
}
