//! Structural similarity (SSIM) and the `ssim=` JPEG quality search.
//!
//! SSIM is Wang, Bovik, Sheikh and Simoncelli, "Image Quality Assessment:
//! From Error Visibility to Structural Similarity", IEEE TIP 13(4), 2004:
//! an 11 x 11 Gaussian window (sigma 1.5), K1 0.01, K2 0.03, L 255, the
//! mean over every window wholly inside the image. A side shorter than 11
//! uses one window over the whole image with equal weights.
//!
//! What is measured: one component directly; three as BT.601 luma; any
//! other count as the lowest per-component score, so a CMYK image passes
//! only if every ink does.

use std::fmt;

use pdfcer_image_codec::decode_image_view;
use pdfcer_import::jpeg_write::{self, JpegOptions};
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::view::DocumentView;

pub use crate::ssim::structural_similarity;

/// An SSIM score or target, 0 to 1, held in ten-thousandths so settings
/// keep `Eq` and `Hash`.
///
/// ```
/// use pdfcer_optimize::SsimScore;
///
/// let t = SsimScore::parse("0.98")?;
/// assert_eq!(t.ten_thousandths(), 9800);
/// assert_eq!(t.to_string(), "0.98");
/// # Ok::<(), String>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SsimScore(u16);

impl SsimScore {
    /// The score `n` / 10000; `None` above 10000.
    #[must_use]
    pub const fn from_ten_thousandths(n: u16) -> Option<Self> {
        if n <= 10_000 { Some(Self(n)) } else { None }
    }

    /// The score in ten-thousandths, 0 to 10000.
    #[must_use]
    pub const fn ten_thousandths(self) -> u16 {
        self.0
    }

    /// The score as a fraction, 0 to 1.
    #[must_use]
    pub fn to_f64(self) -> f64 {
        f64::from(self.0) / 10_000.0
    }

    /// `x` rounded down to a whole ten-thousandth, clamped to 0 to 1.
    #[must_use]
    pub fn from_f64_floor(x: f64) -> Self {
        let n = (x.clamp(0.0, 1.0) * 10_000.0 + 1e-9).floor();
        // In range by the clamp; a NaN clamps to NaN and casts to 0.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Self(n as u16)
    }

    /// Parse a decimal above 0 and at most 1, up to four places.
    ///
    /// # Errors
    ///
    /// A message for anything else.
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad =
            || format!("bad ssim {text:?}; expected a decimal above 0 and at most 1, e.g. 0.98");
        let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
        if frac.len() > 4 || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let whole: u16 = whole.parse().map_err(|_| bad())?;
        let frac: u16 = format!("{frac:0<4}").parse().map_err(|_| bad())?;
        let n = whole
            .checked_mul(10_000)
            .and_then(|w| w.checked_add(frac))
            .ok_or_else(bad)?;
        match Self::from_ten_thousandths(n) {
            Some(s) if n > 0 => Ok(s),
            _ => Err(bad()),
        }
    }
}

impl fmt::Display for SsimScore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = format!("{}.{:04}", self.0 / 10_000, self.0 % 10_000);
        f.write_str(text.trim_end_matches('0').trim_end_matches('.'))
    }
}

/// What an `ssim=` search chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SsimPick {
    /// The target asked for.
    pub target: SsimScore,
    /// The score of the image written, rounded down.
    pub achieved: SsimScore,
    /// Whether `achieved` reaches `target`; when not, the image was
    /// written at the ceiling quality, the closest it could come.
    pub met: bool,
    /// JPEG encodes tried.
    pub trials: u8,
}

/// The lowest quality in `1..=ceiling` whose encode scores at least
/// `target`, found by bisection (SSIM rises with quality, near enough);
/// the ceiling itself when nothing reaches it. `score(q)` encodes at `q`
/// and returns the decoded image's SSIM, `None` if that failed.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn search(
    ceiling: u8,
    target: SsimScore,
    mut score: impl FnMut(u8) -> Option<f64>,
) -> (u8, SsimPick) {
    let mut trials = 0u8;
    let mut trial = |q: u8| {
        trials = trials.saturating_add(1);
        score(q).map(SsimScore::from_f64_floor)
    };
    let top = trial(ceiling).unwrap_or(SsimScore(0));
    let mut best = (ceiling, top);
    if top >= target {
        let (mut lo, mut hi) = (1u8, ceiling);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match trial(mid) {
                Some(s) if s >= target => {
                    best = (mid, s);
                    hi = mid;
                }
                _ => lo = mid + 1,
            }
        }
    }
    let pick = SsimPick {
        target,
        achieved: best.1,
        met: best.1 >= target,
        trials,
    };
    (best.0, pick)
}

/// The JPEG options `ssim=` picks for `pixels` (8-bit, unpadded,
/// `size` x `components`), searching below `opts.quality`, and what it
/// chose. Each trial is decoded by pdfcer's own JPEG decoder.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn jpeg_search(
    view: &DocumentView<'_>,
    pixels: &[u8],
    (size, components): ((u32, u32), u32),
    opts: JpegOptions,
    target: SsimScore,
) -> (JpegOptions, (u8, SsimPick)) {
    let n = u8::try_from(components).unwrap_or(0);
    let mut dict = Dict::new();
    let space: &[u8] = match components {
        1 => b"DeviceGray",
        4 => b"DeviceCMYK",
        _ => b"DeviceRGB",
    };
    for (k, v) in [
        (&b"Width"[..], Object::Integer(i64::from(size.0))),
        (b"Height", Object::Integer(i64::from(size.1))),
        (b"BitsPerComponent", Object::Integer(8)),
        (b"ColorSpace", Object::Name(Name::from(space))),
        (b"Filter", Object::Name(Name::from(&b"DCTDecode"[..]))),
    ] {
        dict.insert(Name::from(k), v);
    }
    let score = |quality: u8| {
        let trial = JpegOptions { quality, ..opts };
        let data = jpeg_write::encode(pixels, size.0, size.1, n, trial).ok()?;
        let back = decode_image_view(view, &dict, &data, false).ok()?;
        structural_similarity(pixels, &back.samples, size.0, size.1, components)
    };
    let (quality, pick) = search(opts.quality, target, score);
    (JpegOptions { quality, ..opts }, (quality, pick))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_parse_and_print() {
        let s = |t| SsimScore::parse(t).map(SsimScore::ten_thousandths);
        assert_eq!(s("0.98"), Ok(9800));
        assert_eq!(s("1"), Ok(10_000));
        assert_eq!(
            s(".5"),
            Err("bad ssim \".5\"; expected a decimal above 0 and at most 1, e.g. 0.98".to_owned())
        );
        assert!(s("0").is_err() && s("1.01").is_err() && s("0.12345").is_err() && s("x").is_err());
        assert_eq!(
            SsimScore::parse("0.9500").map(|v| v.to_string()),
            Ok("0.95".to_owned())
        );
        assert_eq!(SsimScore(10_000).to_string(), "1");
    }

    #[test]
    fn the_search_finds_the_lowest_passing_quality() {
        let (q, pick) = search(100, SsimScore(9500), |q| Some(f64::from(q) / 100.0));
        assert_eq!((q, pick.achieved, pick.met), (95, SsimScore(9500), true));
        assert!(pick.trials <= 9, "{}", pick.trials);
    }

    #[test]
    fn an_unreachable_target_keeps_the_ceiling() {
        let (q, pick) = search(60, SsimScore(9900), |q| Some(f64::from(q) / 100.0));
        assert_eq!(
            (q, pick.achieved, pick.met, pick.trials),
            (60, SsimScore(6000), false, 1)
        );
    }
}
