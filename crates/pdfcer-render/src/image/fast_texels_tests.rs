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
    /// Applied to the generated sample bytes before decoding.
    shaping: Option<fn(&mut Vec<u8>)>,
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
            shaping: None,
        }
    }

    fn with_data(mut self, shaping: fn(&mut Vec<u8>)) -> Self {
        self.shaping = Some(shaping);
        self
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
        let mut data = noise(self.samples, 0x9E37_79B9);
        if let Some(shaping) = self.shaping {
            shaping(&mut data);
        }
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

#[test]
fn packed_gray_matches_inverted_and_truncated() {
    for bits in [1usize, 2, 4] {
        let stride = (37 * bits).div_ceil(8);
        Shape::new(&format!("{GRAY} {bits} /Decode [1 0]"), 37, 9, bits)
            .assert_fast_matches_general();
        // Three whole rows, one cut mid-row, the rest absent.
        Shape::new(&format!("{GRAY} {bits}"), 37, 9, bits)
            .truncated(stride * 3 + 2)
            .assert_fast_matches_general();
    }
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

const CMYK: &str = "/ColorSpace /DeviceCMYK /BitsPerComponent";

#[test]
fn cmyk_fills_the_same_colour_and_ink_planes() {
    for dict in [
        format!("{CMYK} 8"),
        format!("{CMYK} 8 /Decode [1 0 1 0 1 0 1 0]"),
        format!("{CMYK} 8 /Decode [0.1 0.7 -1 2 0 1 1 0]"),
        format!("{CMYK} 4"),
        format!("{CMYK} 1"),
    ] {
        let shape = Shape::new(&dict, 19, 6, 32);
        assert!(shape.decode(false).ink.is_some(), "{dict}");
        shape.assert_fast_matches_general();
        shape
            .truncated(19 * 4 * 2 + 6)
            .assert_fast_matches_general();
    }
}

#[test]
fn cmyk_under_an_alpha_plane_and_either_intent_matches() {
    use pdfcer_color::color::CmykIntent;
    for intent in [CmykIntent::Calibrated, CmykIntent::NeutralBlack] {
        for (w, h) in [(19u32, 6u32), (4, 3)] {
            let dict = format!("{CMYK} 8");
            let mut shape = Shape::new(&dict, 19, 6, 32);
            shape.alpha = alpha_plane(w, h);
            shape.policy.cmyk_intent = intent;
            shape.assert_fast_matches_general();
        }
    }
}

#[test]
fn flat_cmyk_runs_match() {
    // Runs of one colour exercise the reuse of the previous conversion.
    let dict = format!("{CMYK} 8");
    let shape = Shape::new(&dict, 16, 4, 32);
    let flat = |data: &mut Vec<u8>| {
        for texel in data.chunks_mut(16) {
            let head: Vec<u8> = texel.iter().take(4).copied().collect();
            for (b, h) in texel.iter_mut().zip(head.iter().cycle()) {
                *b = *h;
            }
        }
    };
    shape.with_data(flat).assert_fast_matches_general();
}

type Mangle = fn(&mut Vec<u8>);

/// Every other texel repeats one colour, so remembered answers are both
/// reused and displaced within a row.
fn interleave(data: &mut [u8], components: usize) {
    for pair in data.chunks_mut(2 * components) {
        if let Some(head) = pair.get_mut(..components) {
            head.fill(0x40);
        }
    }
}

#[test]
fn remembered_colours_match_when_reused_and_displaced() {
    let tint = "/FunctionType 2 /Domain [0 1] /C0 [0 0 0] /C1 [0.9 0.2 0.4] /N 1.3";
    let spot = format!("/ColorSpace [/Separation /Spot /DeviceRGB << {tint} >>] /BitsPerComponent");
    let lab = "/ColorSpace [/Lab << /WhitePoint [0.95 1 1.09] >>] /BitsPerComponent";
    let cases: [(String, usize, Mangle); 4] = [
        (format!("{CMYK} 8"), 4, |d| interleave(d, 4)),
        (format!("{spot} 8"), 1, |d| interleave(d, 1)),
        (format!("{spot} 4"), 1, |d| interleave(d, 1)),
        (format!("{lab} 8"), 3, |d| interleave(d, 3)),
    ];
    for (dict, components, shaping) in cases {
        for alpha in [None, alpha_plane(40, 30)] {
            let mut shape = Shape::new(&dict, 40, 30, 8 * components).with_data(shaping);
            shape.alpha = alpha;
            shape.assert_fast_matches_general();
        }
    }
}
