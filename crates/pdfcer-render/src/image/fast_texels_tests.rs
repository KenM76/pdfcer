//! Every fast texel loop against the general loop, shape by shape: the two
//! must agree on every byte of every plane and on the notes.

#![allow(clippy::unwrap_used)]

use std::cell::Cell;

use super::super::tests::with_image;
use super::super::{DecodedImage, IccContext, ImageNotes, RenderPolicy, decode_sampled};
use crate::mask::AlphaPlane;

thread_local! {
    static GENERAL_ONLY: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread's decodes must take the general loop.
pub(super) fn general_only() -> bool {
    GENERAL_ONLY.with(Cell::get)
}

/// One image to decode both ways.
struct Shape<'a> {
    /// The dictionary entries after `/Width` and `/Height`.
    dict: &'a str,
    width: u32,
    height: u32,
    /// Sample bytes handed to the texel loop; fewer than the image needs
    /// stands for a truncated stream.
    samples: usize,
    alpha: Option<AlphaPlane>,
    policy: RenderPolicy<'a>,
}

impl<'a> Shape<'a> {
    fn new(dict: &'a str, width: u32, height: u32, bits_per_texel: usize) -> Self {
        let row = (width as usize * bits_per_texel).div_ceil(8);
        Self {
            dict,
            width,
            height,
            samples: row * height as usize,
            alpha: None,
            policy: RenderPolicy::default(),
        }
    }

    fn truncated(mut self, samples: usize) -> Self {
        self.samples = samples;
        self
    }

    fn decode(&self, general: bool) -> DecodedImage {
        let dict = format!(
            "/Width {} /Height {} {}",
            self.width, self.height, self.dict
        );
        let full = Shape::new(self.dict, self.width, self.height, 0)
            .samples
            .max(self.samples);
        let data = noise(full.max(self.samples), 0x9E37_79B9);
        GENERAL_ONLY.with(|g| g.set(general));
        let decoded = with_image(&dict, &data, |view, dict, _, coded, resources| {
            let mut coded = coded.clone();
            coded.samples.truncate(self.samples);
            decode_sampled(
                view,
                dict,
                &coded,
                self.width,
                self.height,
                resources,
                ImageNotes::default(),
                self.alpha.as_ref(),
                None,
                None,
                self.policy,
                IccContext::unmanaged(),
                None,
            )
        });
        GENERAL_ONLY.with(|g| g.set(false));
        decoded.unwrap()
    }

    #[track_caller]
    fn assert_fast_matches_general(&self) {
        let (fast, general) = (self.decode(false), self.decode(true));
        assert_eq!(fast.pixmap.data(), general.pixmap.data(), "{}", self.dict);
        let ink = |d: &DecodedImage| {
            d.ink
                .as_ref()
                .map(|i| (i.cmy.data().to_vec(), i.k.data().to_vec()))
        };
        assert_eq!(ink(&fast), ink(&general), "ink of {}", self.dict);
        assert_eq!(fast.notes, general.notes, "notes of {}", self.dict);
        assert_eq!(fast.gray_source, general.gray_source);
    }
}

/// Deterministic bytes covering the whole 0..=255 range.
fn noise(len: usize, seed: u32) -> Vec<u8> {
    let mut s = seed;
    (0..len)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s.to_le_bytes()[1]
        })
        .collect()
}

const GRAY: &str = "/ColorSpace /DeviceGray /BitsPerComponent";
const RGB: &str = "/ColorSpace /DeviceRGB /BitsPerComponent";

#[test]
fn opaque_gray_and_rgb_match_at_every_depth() {
    for bits in [1usize, 2, 4, 8] {
        Shape::new(&format!("{GRAY} {bits}"), 37, 9, bits).assert_fast_matches_general();
        Shape::new(&format!("{RGB} {bits}"), 37, 9, 3 * bits).assert_fast_matches_general();
    }
}

#[test]
fn opaque_gray_and_rgb_match_under_a_decode_array() {
    Shape::new(&format!("{GRAY} 8 /Decode [1 0]"), 64, 5, 8).assert_fast_matches_general();
    Shape::new(&format!("{RGB} 8 /Decode [0.2 0.9 1 0 -1 2]"), 64, 5, 24)
        .assert_fast_matches_general();
}

#[test]
fn a_truncated_stream_matches_row_by_row() {
    // Whole rows present, one row cut mid-texel, the rest absent.
    Shape::new(&format!("{RGB} 8"), 16, 8, 24)
        .truncated(16 * 3 * 3 + 7)
        .assert_fast_matches_general();
    Shape::new(&format!("{GRAY} 8"), 16, 8, 8)
        .truncated(16 * 2 + 5)
        .assert_fast_matches_general();
}
