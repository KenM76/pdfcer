//! Every block route against the same call with no flat block to find.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::cast_possible_truncation
)]

use super::*;
use crate::compositor::MAX_SPOTS;
use pdfcer_color::color::CmykIntent;
use pdfcer_ink::overprint::ComponentRule;
use tiny_skia::{IntSize, Mask};

const W: u32 = 77;
const H: u32 = 23;
const REGION: (u32, u32, u32, u32) = (3, 1, W - 2, H - 1);

/// Long runs of equal pixels, a new component changing at each run's end.
fn buffer(spots: usize, seed: u32, shift: usize) -> CmykBuffer {
    let mut b = CmykBuffer::new(W, H, CmykIntent::Calibrated, None).unwrap();
    for i in 0..spots {
        let lut = crate::cmyk_buffer::SpotLut::build(|t| [1.0 - t, 1.0, 1.0 - t * 0.5]);
        b.spot_index(format!("Ink{i}").as_bytes(), || lut).unwrap();
    }
    let (mut px, mut s) = (b.pixel(0), seed);
    for idx in 0..(W * H) as usize {
        if (idx + shift).is_multiple_of(29) {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = f32::from((s >> 16) as u8) / 255.0;
            match (s >> 24) % 7 {
                n @ 0..=3 => px.c[n as usize] = v,
                4 if spots > 0 => px.s[(s >> 8) as usize % spots] = v,
                _ => px.a = [0.0, 1.0, v, 1.0][(s >> 9) as usize % 4],
            }
        }
        b.set_pixel(idx, px);
    }
    b.dirty = Some((0, 0, W, H));
    b
}

/// Coverage in runs of solid, clear and one partial value, with mixed edges.
fn coverage() -> Mask {
    let data = (0..(W * H) as usize)
        .map(|i| match (i / 37) % 4 {
            0 => 255,
            1 => 0,
            2 => 96,
            _ => (i * 53 % 256) as u8,
        })
        .collect();
    Mask::from_vec(data, IntSize::from_wh(W, H).unwrap()).unwrap()
}

fn planes(b: &CmykBuffer) -> Vec<[u32; 5 + MAX_SPOTS]> {
    (0..b.alpha.len())
        .map(|i| {
            let p = b.pixel(i);
            let mut bits = [0; 5 + MAX_SPOTS];
            let all = p.c.iter().chain([&p.a]).chain(p.s.iter());
            for (slot, v) in bits.iter_mut().zip(all) {
                *slot = v.to_bits();
            }
            bits
        })
        .collect()
}

/// The per-pixel statement of a paint: `formula` where coverage is not zero.
fn each(
    b: &CmykBuffer,
    cov: &Mask,
    formula: impl Fn(usize, PixelCmyk, f32) -> PixelCmyk,
) -> (CmykBuffer, u32) {
    let (mut out, mut changed) = (b.clone(), 0);
    for y in REGION.1..REGION.3 {
        for x in REGION.0..REGION.2 {
            let i = (y * W + x) as usize;
            let c = f32::from(cov.data()[i]) / 255.0;
            if c > 0.0 {
                let before = b.pixel(i);
                let after = formula(i, before, c);
                changed += u32::from(after != before);
                out.set_pixel(i, after);
            }
        }
    }
    (out, changed)
}

#[test]
fn a_masked_paint_matches_its_pixels() {
    let (colour, cov) = ([0.2, 0.9, 0.0, 0.4], coverage());
    for spots in [0, 2] {
        let mut tint = [0.0; MAX_SPOTS];
        tint[..spots].fill(0.7);
        for blend in [Blend::Normal, Blend::Multiply, Blend::Difference] {
            for alpha in [1.0, 0.35] {
                let start = buffer(spots, 5, 0);
                let (want, n) = each(&start, &cov, |_, before, c| {
                    let source = PixelCmyk {
                        c: colour,
                        s: tint,
                        a: alpha * c,
                    };
                    composite_element_cmyk(before, source, blend)
                });
                let mut got = start.clone();
                let changed = got.composite_mask(&cov, REGION, colour, tint, alpha, blend);
                assert!(planes(&got) == planes(&want), "{spots} {blend:?} {alpha}");
                assert_eq!(changed, n);
            }
        }
    }
}

#[test]
fn an_overprint_matches_its_pixels() {
    let (source, cov) = ([0.2, 0.0, 0.6, 0.0], coverage());
    let rules = [
        ComponentRule::Source,
        ComponentRule::Backdrop,
        ComponentRule::Zero,
        ComponentRule::Zero,
    ];
    for spots in [0, 2] {
        let mut stated = [None; MAX_SPOTS];
        stated[0] = (spots > 0).then_some(0.3);
        let start = buffer(spots, 11, 4);
        let (want, n) = each(&start, &cov, |_, before, c| {
            pdfcer_ink::pixel::overprint_pixel(before, rules, source, stated, c * 0.8)
        });
        let mut got = start.clone();
        let changed = got.composite_overprint(&cov, REGION, rules, source, stated, 0.8);
        assert!(planes(&got) == planes(&want), "{spots}");
        assert_eq!(changed, n);
    }
}

#[test]
fn a_group_matches_its_pixels() {
    for spots in [0, 2] {
        for alpha in [1.0, 0.6] {
            let (start, mut child) = (buffer(spots, 5, 0), buffer(spots, 77, 13));
            child.dirty = Some(REGION);
            let all = Mask::from_vec(vec![255; (W * H) as usize], IntSize::from_wh(W, H).unwrap())
                .unwrap();
            let (want, n) = each(&start, &all, |i, before, _| {
                let mut source = child.pixel(i);
                if source.a <= 0.0 {
                    return before;
                }
                source.a *= alpha;
                composite_element_cmyk(before, source, Blend::Screen)
            });
            let mut got = start.clone();
            assert_eq!(got.composite_buffer(&child, alpha, Blend::Screen), n);
            assert!(planes(&got) == planes(&want), "{spots} {alpha}");
        }
    }
}

#[test]
fn blocks_cover_a_region_once_in_order() {
    let seen: Vec<usize> = blocks(REGION, W).flatten().collect();
    let want: Vec<usize> = (REGION.1..REGION.3)
        .flat_map(|y| (REGION.0..REGION.2).map(move |x| (y * W + x) as usize))
        .collect();
    assert_eq!(seen, want);
}

#[test]
fn a_block_differing_by_one_bit_is_not_flat() {
    let mut b = CmykBuffer::new(20, 1, CmykIntent::Calibrated, None).unwrap();
    let base = PixelCmyk {
        c: [0.25, 0.5, 0.75, 0.125],
        s: b.pixel(0).s,
        a: 0.5,
    };
    (0..20).for_each(|i| b.set_pixel(i, base));
    assert!(flat_pixel(&b, &(2..18)) == Some(base));
    assert!(flat_pixel(&b, &(2..17)).is_none());
    for idx in 2..18 {
        for component in 0..5 {
            let mut px = base;
            match px.c.get_mut(component) {
                Some(v) => *v = v.next_up(),
                None => px.a = px.a.next_up(),
            }
            b.set_pixel(idx, px);
            assert!(flat_pixel(&b, &(2..18)).is_none(), "{idx} {component}");
            b.set_pixel(idx, base);
        }
    }
}

/// A one-pixel region never holds a whole block.
#[test]
fn a_knockout_group_matches_its_pixels() {
    let full = Mask::from_vec(vec![255; 32], IntSize::from_wh(32, 1).unwrap()).unwrap();
    let paint = |b: &mut CmykBuffer, region| {
        let (none, rule) = ([0.0; MAX_SPOTS], [ComponentRule::Source; 4]);
        b.composite_mask(
            &full,
            region,
            [1.0, 0.0, 0.0, 0.0],
            none,
            0.5,
            Blend::Normal,
        );
        b.composite_mask(
            &full,
            region,
            [0.0, 1.0, 0.0, 0.0],
            none,
            0.5,
            Blend::Normal,
        );
        b.composite_overprint(
            &full,
            region,
            rule,
            [0.0, 0.0, 1.0, 0.0],
            [None; MAX_SPOTS],
            0.5,
        );
    };
    let paper = CmykBuffer::new(32, 1, CmykIntent::Calibrated, None).unwrap();
    let mut whole = paper.clone().into_knockout(&paper).unwrap();
    let mut single = paper.clone().into_knockout(&paper).unwrap();
    paint(&mut whole, (0, 0, 32, 1));
    (0..32).for_each(|x| paint(&mut single, (x, 0, x + 1, 1)));
    assert!(planes(&whole.finish_knockout()) == planes(&single.finish_knockout()));
}
