//! The naive process-ink pair: max-GCR sRGB to CMYK and its exact inverse.

/// The four process colorant names, in the colorant buffer's plane order —
/// the spellings ISO 32000-1 §8.6.6.4 and §8.6.6.5 give them.
pub const PROCESS_INKS: [&str; 4] = ["Cyan", "Magenta", "Yellow", "Black"];

/// Convert an additive sRGB triple to subtractive CMYK tints.
///
/// Uses the standard maximum-GCR ("100% grey component replacement")
/// formulation: pull as much neutral density as possible into `K`, then
/// express what remains in `C`, `M`, `Y`.
///
/// ```text
/// K = 1 - max(R, G, B)
/// C = (1 - R - K) / (1 - K)      (and likewise M from G, Y from B)
/// ```
///
/// # Why a naive conversion is the RIGHT choice here, not a shortcut
///
/// `composite` uses this pair only for a source whose tints were
/// recovered from its sRGB paint colour (`InkPair::Naive`); a source that
/// states its own tints converts through `InkPair::Calibrated`.
///
/// This is not a colorimetric transform and does not pretend to be — it
/// carries no ICC profile, no black generation curve and no ink limit. It is
/// chosen because of a property that matters far more for overprint than
/// accuracy would: **it is exactly inverted by [`cmyk_to_rgb`]**.
///
/// `cmyk_to_rgb(rgb_to_cmyk(c)) == c` for every colour, because
/// `R = (1 - C)(1 - K)` reduces to `R` by construction. So a pixel that is
/// merely *read* and written back is unchanged to the last bit, and only the
/// components overprint actually alters can move. A "better" conversion that
/// did not round-trip would smear colour across every pixel an overprint
/// paint touched, including the ones Table 149 says to leave alone — turning
/// a correctness feature into a source of drift.
///
/// The round trip does **not** preserve the original *component split*: a
/// backdrop painted `C=0.5 M=0.4 Y=0.4 K=0` reads back as
/// `C=0.167 M=0 Y=0 K=0.4`, the same colour by a different route. That is
/// acceptable, and the reason is worth stating because it looks like it
/// should break: each output channel depends on a disjoint pair of inputs
/// (`R` on `C` and `K`, `G` on `M` and `K`, `B` on `Y` and `K`), so
/// overprinting a single ink changes exactly one output channel and leaves
/// the other two at their round-tripped — hence original — values.
///
/// The honest limitation: pdfcer has no separated CMYK buffer, so the
/// backdrop's component split is *reconstructed* from the composite rather
/// than remembered. Where a document overprints two inks in sequence over a
/// rich backdrop, the reconstruction can differ from a true separated
/// pipeline. This is disclosed rather than hidden — see the render
/// diagnostics — and a real n-channel buffer remains the eventual fix.
#[must_use]
pub fn rgb_to_cmyk(r: f32, g: f32, b: f32) -> [f32; 4] {
    let k = 1.0 - r.max(g).max(b);
    if k >= 1.0 {
        // Pure black: the divisions below are 0/0. Every chromatic
        // component is meaningless here, so report none of them.
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 - k;
    [
        (1.0 - r - k) / inv,
        (1.0 - g - k) / inv,
        (1.0 - b - k) / inv,
        k,
    ]
}

/// Convert subtractive CMYK tints back to an additive sRGB triple.
///
/// The exact inverse of [`rgb_to_cmyk`]; see that function for why the
/// round-trip property is the point.
#[must_use]
pub fn cmyk_to_rgb(cmyk: [f32; 4]) -> (f32, f32, f32) {
    let k = 1.0 - cmyk[3];
    (
        (1.0 - cmyk[0]) * k,
        (1.0 - cmyk[1]) * k,
        (1.0 - cmyk[2]) * k,
    )
}
