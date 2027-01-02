//! Rows of pixels against the same formula taken one pixel at a time.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]

use super::*;
use tiny_skia::{BlendMode, Mask};

const W: u32 = 83;
const H: u32 = 31;
const REGION: Region = (2, 1, W - 3, H - 1);

/// Long runs of equal pixels, clear, partial and solid.
fn raster(seed: u32, opaque: bool) -> Pixmap {
    let (mut out, mut s) = (Pixmap::new(W, H).unwrap(), seed);
    let mut px = PremultipliedColorU8::TRANSPARENT;
    for (i, slot) in out.pixels_mut().iter_mut().enumerate() {
        if i.is_multiple_of(23) || i % 211 < 9 {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let a = [0, 255, (s >> 8) as u8, 255][(s >> 30) as usize];
            let a = if opaque { 255 } else { a };
            let c = |shift: u32| ((s >> shift) as u8).min(a);
            px = PremultipliedColorU8::from_rgba(c(3), c(11), c(19), a).unwrap();
        }
        *slot = px;
    }
    out
}

fn target(isolated: bool) -> KnockoutTarget {
    let initial = if isolated {
        Pixmap::new(W, H).unwrap()
    } else {
        raster(3, false)
    };
    let mut k = KnockoutTarget::new(initial).ok().unwrap();
    k.touch(k.whole());
    k
}

fn bits(k: &KnockoutTarget) -> (Vec<u8>, Vec<u32>) {
    let alpha = k.group_alpha.iter().map(|v| v.to_bits()).collect();
    (k.accum.data().to_vec(), alpha)
}

fn indices() -> impl Iterator<Item = usize> {
    (REGION.1..REGION.3).flat_map(|y| row(y, REGION.0, REGION.2, W))
}

/// Two elements, so the second meets an accumulator that is not the backdrop.
fn paint(k: &mut KnockoutTarget, blend: Blend, by_pixel: bool) {
    for (seed, opacity) in [(5, 1.0), (91, 0.4)] {
        let source = raster(seed, false);
        if by_pixel {
            for i in indices() {
                let s = Pixel::from_premultiplied(*source.pixels().get(i).unwrap());
                if s.a > 0.0 {
                    k.accumulate_one(i, s.c, s.a, opacity, blend);
                }
            }
        } else {
            let to = (&mut k.accum, &mut *k.group_alpha);
            accumulate(&source, &k.initial, to, REGION, Element { opacity, blend });
        }
    }
}

#[test]
fn an_element_matches_its_pixels() {
    for isolated in [true, false] {
        for blend in [Blend::Normal, Blend::Multiply, Blend::Difference] {
            let (mut fast, mut slow) = (target(isolated), target(isolated));
            paint(&mut fast, blend, false);
            paint(&mut slow, blend, true);
            assert!(bits(&fast) == bits(&slow), "{isolated} {blend:?}");
        }
    }
}

#[test]
fn a_finished_group_matches_its_pixels() {
    let coverage = raster(17, false);
    let coverage = coverage.pixels().iter().map(|p| p.alpha()).collect();
    let size = tiny_skia::IntSize::from_wh(W, H).unwrap();
    let mask = Mask::from_vec(coverage, size).unwrap();
    for case in 0..24_usize {
        let (isolated, masked, direct) = (case & 1 == 0, case & 2 == 0, case & 4 == 0);
        let mut k = target(isolated);
        paint(&mut k, Blend::Normal, false);
        k.touched = Some(REGION);
        if direct {
            k.approximated = 1;
            // Whole blocks no element reached, only direct paint.
            k.group_alpha[row(5, 0, W, W)].fill(0.0);
            for i in indices().filter(|i| i % 97 < 40) {
                *k.accum.pixels_mut().get_mut(i).unwrap() =
                    PremultipliedColorU8::from_rgba(9, 8, 7, 250).unwrap();
            }
        }
        let paint = LayerPaint {
            opacity: [1.0, 0.3][(case + case / 8) % 2],
            blend: [
                BlendMode::SourceOver,
                BlendMode::Multiply,
                BlendMode::Screen,
            ][case / 8],
            nonseparable: None,
        };
        let mask = masked.then_some(&mask);
        let mut want = if isolated {
            raster(40, case & 8 == 0)
        } else {
            k.initial.clone()
        };
        let mut got = want.clone();
        for i in indices() {
            let to = want.pixels_mut().get_mut(i).unwrap();
            let start = *k.initial.pixels().get(i).unwrap();
            let (over, agn) = (*k.accum.pixels().get(i).unwrap(), k.group_alpha[i]);
            let Some(px) = result_of(agn, over, start, direct) else {
                continue;
            };
            let g = Pixel::from_premultiplied(
                mask.map_or(px, |m| mask_pixel(px, *m.data().get(i).unwrap())),
            );
            if g.a > 0.0 {
                let source = Pixel {
                    c: g.c,
                    a: g.a * paint.opacity,
                };
                let under = Pixel::from_premultiplied(*to);
                *to = composite_element(under, source, layer_blend(paint))
                    .to_premultiplied()
                    .unwrap();
            }
        }
        k.finish(&mut got, isolated.then_some(&k.initial), paint, mask);
        assert!(got.data() == want.data(), "case {case}");
    }
}

#[test]
fn a_block_differing_by_one_step_is_not_flat() {
    let px = PremultipliedColorU8::from_rgba(10, 20, 30, 40).unwrap();
    let mut buf = Pixmap::new(20, 1).unwrap();
    buf.pixels_mut().fill(px);
    let mut alpha = vec![0.5_f32; 20];
    let at = 2..18;
    assert_eq!(flat(&buf, &at), Some(px));
    assert_eq!(flat_alpha(&alpha, &at), Some(0.5));
    assert_eq!(flat(&buf, &(2..17)), None);
    assert_eq!(flat_alpha(&alpha, &(2..17)), None);
    for i in at.clone() {
        for byte in 0..4 {
            buf.data_mut()[i * 4 + byte] ^= 1;
            assert_eq!(flat(&buf, &at), None, "{i} {byte}");
            buf.data_mut()[i * 4 + byte] ^= 1;
        }
        alpha[i] = alpha[i].next_up();
        assert_eq!(flat_alpha(&alpha, &at), None, "{i}");
        alpha[i] = 0.5;
    }
}
