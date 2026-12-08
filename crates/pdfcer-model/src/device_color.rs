//! The device colour value written into annotation `/C` / `/IC` arrays and
//! content-stream colour operators (ISO 32000-1 §8.6.3, §12.5.6). A value
//! type only; colour conversion belongs to `pdfcer-color`.

use crate::object::Object;
use crate::writer::content::ContentBuilder;

/// A device colour for a markup annotation's stroke/fill and its `/C` /
/// `/IC` arrays (§12.5.6). The array length selects the device colour
/// space exactly as §8.6.3 does: 1 → DeviceGray, 3 → DeviceRGB,
/// 4 → DeviceCMYK (0 → "no colour / transparent", handled by the callers
/// that accept `Option<Color>`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Color {
    /// DeviceGray (0.0 = black, 1.0 = white).
    Gray(f64),
    /// DeviceRGB, each channel 0.0–1.0.
    Rgb(f64, f64, f64),
    /// DeviceCMYK, each channel 0.0–1.0.
    Cmyk(f64, f64, f64, f64),
}

impl Color {
    /// The `/C` / `/IC` array form (§12.5.6): 1, 3 or 4 numbers.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn to_array(self) -> Object {
        let nums = match self {
            Self::Gray(g) => vec![g],
            Self::Rgb(r, g, b) => vec![r, g, b],
            Self::Cmyk(c, m, y, k) => vec![c, m, y, k],
        };
        Object::Array(nums.into_iter().map(Object::Real).collect())
    }

    /// Apply as the stroking colour in the content stream (§8.6 device
    /// operators). Must be emitted before the path (W-E).
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn apply_stroke(self, b: &mut ContentBuilder) {
        match self {
            Self::Gray(g) => b.set_stroke_gray(g),
            Self::Rgb(r, g, bl) => b.set_stroke_rgb(r, g, bl),
            Self::Cmyk(c, m, y, k) => b.set_stroke_cmyk(c, m, y, k),
        }
    }

    /// The colour as three 0..1 `DeviceRGB` numbers: what pdfcer renders it
    /// as, so a shell's swatch matches the page. Gray is exact; CMYK goes
    /// through `crate::color::cmyk_to_srgb`. Also the value written for a
    /// key the standard types as RGB (a Redact `/IC`, Table 192).
    ///
    /// ```
    /// use pdfcer_model::device_color::Color;
    /// assert_eq!(Color::Gray(0.5).to_device_rgb(), [0.5, 0.5, 0.5]);
    /// let [r, g, b] = Color::Cmyk(0.0, 0.0, 0.0, 1.0).to_device_rgb();
    /// assert!(r < 0.3 && g < 0.3 && b < 0.3);
    /// ```
    #[must_use]
    pub fn to_device_rgb(self) -> [f64; 3] {
        let srgb = |v: [f32; 3]| v.map(f64::from);
        match self {
            Self::Gray(g) => [g, g, g],
            Self::Rgb(r, g, b) => [r, g, b],
            #[allow(clippy::cast_possible_truncation)] // colour channels are 0..1
            Self::Cmyk(c, m, y, k) => srgb(pdfcer_color::color::cmyk_to_srgb(
                c as f32, m as f32, y as f32, k as f32,
            )),
        }
    }

    /// Apply as the non-stroking (fill) colour in the content stream.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn apply_fill(self, b: &mut ContentBuilder) {
        match self {
            Self::Gray(g) => b.set_fill_gray(g),
            Self::Rgb(r, g, bl) => b.set_fill_rgb(r, g, bl),
            Self::Cmyk(c, m, y, k) => b.set_fill_cmyk(c, m, y, k),
        }
    }
}

/// Widen an `/MK` component to the number the FILE said, not to the number
/// the `f32` happens to be.
///
/// `MkColor` stores components as `f32`, so `f64::from` widens the binary
/// value and `0.2` prints as `0.20000000298023224` — seventeen digits that
/// assert a precision the producer never wrote, in a content stream, once per
/// component. Round-tripping through `f32`'s shortest-round-trip `Display`
/// restores `0.2`.
///
/// This matters beyond tidiness: rule 3 makes a re-emitted object's bytes
/// part of the contract, and an appearance regenerated from a colour read out
/// of the same file should come back with the same digits it went in with.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn mk_component(v: f32) -> f64 {
    v.to_string().parse::<f64>().unwrap_or(f64::from(v))
}
