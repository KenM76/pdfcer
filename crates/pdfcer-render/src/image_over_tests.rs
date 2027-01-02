//! The upright-image route against tiny-skia's pattern shader.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use super::*;
use crate::device_clip::{FitPaint, with_row_origin};
use tiny_skia::{Paint, PathBuilder, Pattern, Rect, SpreadMode};

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    fn unit(&mut self) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0
    }
    fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

/// Premultiplied noise with opaque, clear and translucent stretches.
fn noise(w: u32, h: u32, r: &mut Rng) -> Pixmap {
    let mut p = Pixmap::new(w, h).unwrap();
    let mut alpha = 255;
    for px in pixels_mut(&mut p) {
        if r.next().is_multiple_of(9) {
            alpha = [255, 255, 0, r.next() % 256][(r.next() % 4) as usize];
        }
        let c = |v: u32| (v % (alpha + 1)) as u8;
        *px = [c(r.next()), c(r.next()), c(r.next()), alpha as u8];
    }
    p
}

fn clip(w: u32, h: u32, r: &mut Rng) -> Mask {
    let mut m = Mask::new(w, h).unwrap();
    let mut v = 255;
    for b in m.data_mut() {
        if r.next().is_multiple_of(23) {
            v = [255, 255, 0, r.next() % 256][(r.next() % 4) as usize] as u8;
        }
        *b = v;
    }
    m
}

fn pipeline(dst: &mut Pixmap, d: &Draw<'_>) {
    let paint = Paint {
        shader: Pattern::new(
            d.texels.as_ref(),
            SpreadMode::Pad,
            d.quality,
            d.opacity,
            d.to_path,
        ),
        blend_mode: d.blend,
        anti_alias: d.anti_alias,
        force_hq_pipeline: false,
    };
    dst.fill_path_fit(d.path, &paint, FillRule::Winding, d.ctm, d.clip);
}

fn unit_square() -> Path {
    PathBuilder::from_rect(Rect::from_ltrb(0.0, 0.0, 1.0, 1.0).unwrap())
}

#[test]
fn upright_images_match_the_pipeline_at_every_placement() {
    let mut r = Rng(0x1234_5679);
    let square = unit_square();
    let (w, h) = (97, 150);
    for case in 0..1500_u32 {
        let (tw, th) = (1 + r.next() % 40, 1 + r.next() % 40);
        let texels = noise(tw, th, &mut r);
        let back = noise(w, h, &mut r);
        let mask = clip(w, h, &mut r);
        let whole = case.is_multiple_of(5);
        let snap = |v: f32| if whole { v.round() } else { v };
        let flip = |v: f32, on: bool| if on { -v } else { v };
        let (sx, sy) = if case.is_multiple_of(11) {
            (tw as f32, th as f32)
        } else {
            (
                snap(r.between(0.3, 160.0)).max(0.3),
                snap(r.between(0.3, 220.0)).max(0.3),
            )
        };
        let ctm = Transform::from_row(
            flip(sx, r.next().is_multiple_of(3)),
            0.0,
            0.0,
            flip(sy, r.next().is_multiple_of(2)),
            snap(r.between(-60.0, 120.0)),
            snap(r.between(-60.0, 180.0)),
        );
        let d = Draw {
            texels: &texels,
            to_path: Transform::from_row(1.0 / tw as f32, 0.0, 0.0, -1.0 / th as f32, 0.0, 1.0),
            path: &square,
            ctm,
            quality: [FilterQuality::Nearest, FilterQuality::Bilinear][(case % 2) as usize],
            opacity: [1.0, 1.0, 0.37][(case % 3) as usize],
            blend: BlendMode::SourceOver,
            anti_alias: !r.next().is_multiple_of(4),
            clip: (r.next().is_multiple_of(2)).then_some(&mask),
        };
        let origin = [0, 0, 64][(r.next() % 3) as usize];
        let (mut got, mut want) = (back.clone(), back);
        with_row_origin(origin, || {
            assert!(draw(&mut got, &d), "declined case {case}");
            pipeline(&mut want, &d);
        });
        assert!(got.data() == want.data(), "case {case}: {ctm:?}");
    }
}

#[test]
fn what_the_route_cannot_reproduce_is_declined_untouched() {
    let mut r = Rng(77);
    let (texels, back) = (noise(8, 8, &mut r), noise(40, 40, &mut r));
    let (square, small) = (unit_square(), Mask::new(39, 40).unwrap());
    let base = || Draw {
        texels: &texels,
        to_path: Transform::from_scale(0.125, 0.125),
        path: &square,
        ctm: Transform::from_row(30.0, 0.0, 0.0, 30.0, 3.3, 4.4),
        quality: FilterQuality::Nearest,
        opacity: 1.0,
        blend: BlendMode::SourceOver,
        anti_alias: true,
        clip: None,
    };
    let cases = [
        Draw {
            ctm: Transform::from_row(30.0, 1.0, 0.0, 30.0, 3.3, 4.4),
            ..base()
        },
        Draw {
            ctm: Transform::from_row(30.0, 0.0, 0.0, 0.0, 3.3, 4.4),
            ..base()
        },
        Draw {
            blend: BlendMode::Multiply,
            ..base()
        },
        Draw {
            quality: FilterQuality::Bicubic,
            ..base()
        },
        Draw {
            clip: Some(&small),
            ..base()
        },
    ];
    for (i, d) in cases.iter().enumerate() {
        let mut got = back.clone();
        assert!(!draw(&mut got, d), "case {i}");
        assert!(got.data() == back.data(), "case {i}");
    }
}
