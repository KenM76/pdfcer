//! [`super::composite`] against tiny-skia's own `draw_pixmap`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

/// `src` over `dest` through tiny-skia's pipeline.
fn reference(dest: &Pixmap, src: &Pixmap, opacity: f32) -> Pixmap {
    let mut out = dest.clone();
    let paint = PixmapPaint {
        opacity,
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Nearest,
    };
    out.draw_pixmap(0, 0, src.as_ref(), &paint, Transform::identity(), None);
    out
}

/// Every stored (source channel, destination channel) pair at source alpha
/// `a`: 256 destination values across, the legal source values down. Each
/// pair fills a run, so the transparent, opaque and mixed blocks all occur.
fn every_pair(a: u8) -> (Pixmap, Pixmap) {
    let mut src = Pixmap::new(256, u32::from(a) + 1).unwrap();
    let mut dst = src.clone();
    for (i, (s, d)) in pixels_mut(&mut src)
        .iter_mut()
        .zip(pixels_mut(&mut dst))
        .enumerate()
    {
        let (x, y) = ((i % 256) as u8, (i / 256) as u8);
        *s = [y, a - y, y, a];
        *d = [x, x, x / 2, x];
    }
    (src, dst)
}

/// Exhaustive over every legal premultiplied source byte, its alpha and the
/// destination byte, at full and at partial opacity.
#[test]
fn every_byte_triple_matches_the_pipeline() {
    for a in 0..=255 {
        let (src, dst) = every_pair(a);
        for opacity in [1.0, 0.5, 0.3, 1.0 / 255.0, 0.999, 0.0] {
            let want = reference(&dst, &src, opacity);
            let mut got = dst.clone();
            composite(&mut got, &src, None, None, opacity);
            assert!(got.data() == want.data(), "alpha {a} opacity {opacity}");
        }
    }
}

/// Blocks that mix transparent, partial and opaque pixels, and a rectangle
/// that leaves everything outside it alone.
#[test]
fn a_mixed_group_matches_the_pipeline_inside_its_rectangle() {
    let (w, h) = (101, 37);
    let mut seed = 0x9e37_79b9_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as u8
    };
    let mut src = Pixmap::new(w, h).unwrap();
    let mut dst = src.clone();
    for (i, s) in pixels_mut(&mut src).iter_mut().enumerate() {
        let a = match i / 13 % 4 {
            0 => 0,
            1 => 255,
            2 if next() > 128 => 255,
            _ => next(),
        };
        *s = [next().min(a), next().min(a), next().min(a), a];
    }
    for d in pixels_mut(&mut dst) {
        let a = next();
        *d = [next().min(a), next().min(a), next().min(a), a];
    }
    let rect = IntRect::from_xywh(5, 3, 70, 29).unwrap();
    let mut mask = Mask::new(w, h).unwrap();
    for (i, m) in mask.data_mut().iter_mut().enumerate() {
        *m = if i % 50 < 20 { 255 } else { next() };
    }
    for (opacity, mask) in [
        (1.0, None),
        (0.62, None),
        (1.0, Some(&mask)),
        (0.62, Some(&mask)),
    ] {
        let mut copy = src.clone();
        if let Some(m) = mask {
            crate::canvas::apply_mask(&mut copy, m);
        }
        let want = reference(&dst, &copy, opacity);
        let mut got = dst.clone();
        composite(&mut got, &src, mask, Some(rect), opacity);
        for (i, px) in pixels(&got).iter().enumerate() {
            let (x, y) = (i as i32 % w as i32, i as i32 / w as i32);
            let inside = (5..75).contains(&x) && (3..32).contains(&y);
            let whole = if inside { &want } else { &dst };
            assert_eq!(*px, pixels(whole)[i], "({x}, {y}) at {opacity}");
        }
    }
}
