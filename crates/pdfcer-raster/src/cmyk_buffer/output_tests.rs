//! The whole-buffer conversions against the same formula taken one pixel at
//! a time, with nothing remembered between pixels.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use super::*;
use pdfcer_color::color::{CmykIntent, cmyk_to_srgb_with};

/// Runs of equal pixels, with clear, partial and solid alpha; inks differ
/// by one component at a time so a run ends on any of them. Every other row
/// is one run.
fn buffer(intent: CmykIntent, spots: usize) -> CmykBuffer {
    let (w, h) = (61, 37);
    let mut b = CmykBuffer::new(w, h, intent, None).unwrap();
    for i in 0..spots {
        let lut = SpotLut::build(|t| [1.0 - t, 1.0 - t * 0.5, 1.0 - t * 0.25]);
        b.spot_index(format!("Ink{i}").as_bytes(), || lut).unwrap();
    }
    let (mut px, mut seed) = (b.pixel(0), 9_u32);
    for idx in 0..(w * h) as usize {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let v = f32::from((seed >> 16) as u8) / 255.0;
        match (seed >> 24) % 16 {
            _ if idx / 61 % 2 == 1 => {}
            n @ 0..=3 => px.c[n as usize] = v,
            4 => px.a = [0.0, 1.0, v, 0.001][idx % 4],
            5 | 6 if spots > 0 => px.s[idx % spots] = [0.0, v][idx / 2 % 2],
            _ => {}
        }
        b.set_pixel(idx, px);
    }
    b
}

fn slow(b: &CmykBuffer, intent: CmykIntent, white: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for idx in 0..b.alpha.len() {
        let PixelCmyk { c, a, .. } = b.pixel(idx);
        if a <= 0.0 {
            out.extend([if white { 255 } else { 0 }; 4]);
            continue;
        }
        let rgb = cmyk_to_srgb_with(intent, c[0], c[1], c[2], c[3]);
        for v in fold_spots_srgb(b, idx, rgb) {
            let v = if white {
                a.mul_add(v, 1.0 - a).clamp(0.0, 1.0) * 255.0
            } else {
                v.clamp(0.0, 1.0) * a * 255.0
            };
            out.push(v.round() as u8);
        }
        out.push(if white {
            255
        } else {
            (a * 255.0).round() as u8
        });
    }
    out
}

#[test]
fn a_whole_buffer_converts_as_its_pixels_do() {
    for intent in [CmykIntent::Calibrated, CmykIntent::NeutralBlack] {
        for spots in [0, 2] {
            let b = buffer(intent, spots);
            let over = b.to_srgb_over_white().unwrap();
            assert!(over.data() == slow(&b, intent, true), "{intent:?} {spots}");
            let clear = b.to_srgb_transparent().unwrap();
            assert!(
                clear.data() == slow(&b, intent, false),
                "{intent:?} {spots}"
            );
        }
    }
}
