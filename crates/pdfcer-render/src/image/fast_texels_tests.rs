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

fn indexed(bits: usize, hival: usize, decode: &str) -> String {
    let lookup: String = noise(3 * (hival + 1), 7)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    format!(
        "/ColorSpace [/Indexed /DeviceRGB {hival} <{lookup}>] /BitsPerComponent {bits} {decode}"
    )
}

fn alpha_plane(width: u32, height: u32) -> Option<AlphaPlane> {
    AlphaPlane::from_bytes(width, height, noise((width * height) as usize, 99))
}

#[test]
fn indexed_matches_at_every_depth() {
    for (bits, hival) in [(1usize, 1usize), (2, 3), (4, 15), (8, 255)] {
        let dict = indexed(bits, hival, "");
        Shape::new(&dict, 41, 7, bits).assert_fast_matches_general();
    }
}

#[test]
fn an_index_past_a_short_palette_is_black_and_noted_on_both_routes() {
    let dict = indexed(8, 99, "");
    let shape = Shape::new(&dict, 41, 7, 8);
    assert!(shape.decode(false).notes.palette_out_of_range);
    shape.assert_fast_matches_general();
    let dict = indexed(4, 15, "");
    assert!(
        !Shape::new(&dict, 9, 3, 4)
            .decode(false)
            .notes
            .palette_out_of_range
    );
}

#[test]
fn indexed_matches_under_a_decode_array_and_truncation() {
    for decode in ["/Decode [255 0]", "/Decode [0 100.4]", "/Decode [-20 300]"] {
        let dict = indexed(8, 255, decode);
        Shape::new(&dict, 33, 6, 8).assert_fast_matches_general();
    }
    let dict = indexed(8, 255, "");
    Shape::new(&dict, 16, 8, 8)
        .truncated(16 * 2 + 5)
        .assert_fast_matches_general();
}

#[test]
fn indexed_under_an_alpha_plane_matches() {
    for (w, h) in [(24u32, 10u32), (5, 3)] {
        let dict = indexed(8, 200, "");
        let mut shape = Shape::new(&dict, 24, 10, 8);
        shape.alpha = alpha_plane(w, h);
        assert!(shape.alpha.is_some());
        shape.assert_fast_matches_general();
    }
}

#[test]
fn gray_and_rgb_under_an_alpha_plane_match() {
    for (w, h) in [(24u32, 10u32), (7, 4)] {
        for dict in [
            format!("{GRAY} 8"),
            format!("{RGB} 8"),
            format!("{RGB} 8 /Decode [0.2 0.9 1 0 -1 2]"),
            format!("{GRAY} 2"),
            format!("{RGB} 4"),
        ] {
            let bits = if dict.starts_with(GRAY) { 8 } else { 24 };
            let mut shape = Shape::new(&dict, 24, 10, bits);
            shape.alpha = alpha_plane(w, h);
            shape.assert_fast_matches_general();
            shape.truncated(24 * 3 + 11).assert_fast_matches_general();
        }
    }
}
