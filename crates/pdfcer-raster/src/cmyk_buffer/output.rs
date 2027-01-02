//! Conversion of the buffer to an sRGB pixmap for display or proofing.

use super::*;

impl CmykBuffer {
    /// **§11.4.7's collapse**: convert to sRGB, then composite over the
    /// white medium — in that order.
    ///
    /// # The order is the whole point of this function
    ///
    /// §11.4.7 requires the page group's result be converted to the
    /// device's native colour space **before being composited with the
    /// context-dependent backdrop**. So:
    ///
    /// ```text
    /// C_srgb = cmyk_to_srgb(C_g)                 // first
    /// C_out  = (1 − α_g) × White + α_g × C_srgb  // second
    /// ```
    ///
    /// and **not** the reverse. The reverse — flatten onto CMYK white
    /// (`[0,0,0,0]`, no ink) and then convert — is the intuitive order and
    /// is wrong, because the conversion is non-affine: it is a fitted
    /// lattice with clamping, so it does not commute with a linear
    /// interpolation. Both orders produce something that looks like a
    /// page; only one is conformant.
    ///
    /// A worked number using the standard's *own* crude §10.4.2.5
    /// conversion, whose `min()` supplies the non-affinity: a 50 % Normal
    /// composite of `C = M = Y = K = 0.9` over paper white gives
    /// `0.100` per channel composited-then-converted (8-bit `25`) against
    /// `0.500` converted-then-composited (8-bit `128`). The worst
    /// single-channel divergence over 4 × 10⁵ random CMYK pairs is
    /// `0.459` — 8-bit `0` against `117`.
    ///
    /// # The intent the standard asks for, and the knob pdfcer actually has
    ///
    /// ISO 32000-2 §11.4.7 (absent from 2008) requires this conversion use
    /// **`RelativeColorimetric`** unless the processor has an
    /// implementation-dependent way of specifying otherwise, and leaves
    /// black point compensation implementation-dependent. `intent` is
    /// pdfcer's own [`pdfcer_color::color::CmykIntent`] — the setting the
    /// operator can already change — which *is* that
    /// implementation-dependent way, and its default is the lattice fitted
    /// against a reference renderer rather than a naive formula.
    ///
    /// **Do not read `CmykIntent` as an ICC rendering intent.** It names a
    /// fitted lookup table (`calibrated` / `neutral_black`), not a
    /// colorimetric mapping. The PDF rendering intent (`/RI`, `ri`) selects the
    /// ICC transform for managed sources; it does not reach this table,
    /// and that is the reason no table here can reach a gamut clamp: a clamp
    /// is a discontinuity at the gamut boundary and an interpolated lattice
    /// smooths across it, whichever way it is fitted.
    ///
    /// # Returns
    ///
    /// `None` only if a `Pixmap` of this buffer's dimensions cannot be
    /// allocated, which cannot happen for a buffer that already exists at
    /// those dimensions but is propagated rather than unwrapped because
    /// `Pixmap::new` is the authority on its own invariants.
    pub fn to_srgb_over_white(&self) -> Option<Pixmap> {
        let mut out = Pixmap::new(self.width, self.height)?;
        // A transparent pixel's undefined colour is multiplied by zero in
        // step two, which leaves exactly the medium.
        out.data_mut().fill(u8::MAX);
        let mut memo = SrgbMemo::new(self.intent);
        self.each_painted(out.pixels_mut(), |idx, a| {
            // Step one: convert the group's colour, in the group's
            // space, to the device's.
            let rgb = memo.convert(process_at(self, idx));
            // Step one-and-a-half: ISO 32000-2 §10.8.3's separation
            // simulation, folding this page's SPOT colorants in. See
            // `spot_simulated_srgb` -- it is a MULTIPLY, per step (c), and
            // it is the identity on the 98.6% of pages that name no spot
            // colorant, because the roster is then empty and the loop does
            // not run.
            let rgb = fold_spots_srgb(self, idx, rgb);
            // Step two, and ONLY now: §11.4.7's media composite, in the
            // DESTINATION space. White is 1.0 per channel here because
            // this is sRGB; in CMYK it would have been zero ink, and
            // performing this step there is the defect this ordering
            // exists to prevent.
            let over_white = |c: f32| a.fused(c, 1.0 - a);
            let q = |v: f32| round_to_u8(v.clamp(0.0, 1.0) * 255.0);
            // The page is opaque once composited onto the medium: §11.4.7
            // composites the page group onto an opaque white backdrop, and
            // an opaque backdrop yields an opaque result. Emitting the
            // group's own alpha here instead would hand a downstream
            // consumer a page that is transparent where the artwork is
            // thin, which is not what a sheet of paper does.
            tiny_skia::PremultipliedColorU8::from_rgba(
                q(over_white(rgb[0])),
                q(over_white(rgb[1])),
                q(over_white(rgb[2])),
                255,
            )
        });
        Some(out)
    }

    /// Store `convert(idx, alpha)` at every pixel whose alpha is not zero.
    /// `convert` must depend on the pixel's own planes alone: a run of equal
    /// pixels without spot inks converts once. A `None` leaves the pixel.
    fn each_painted(
        &self,
        out: &mut [tiny_skia::PremultipliedColorU8],
        mut convert: impl FnMut(usize, Chan) -> Option<tiny_skia::PremultipliedColorU8>,
    ) {
        // Every pixel, not the dirty region: `set_pixel` does not mark it.
        let mut last = None;
        for span in blocks((0, 0, self.width, self.height), self.width) {
            if let Some(px) = flat_pixel(self, &span) {
                let a = px.a.clamp(0.0, 1.0);
                if a > 0.0
                    && let Some(px) = convert(span.start, a)
                    && let Some(block) = out.get_mut(span)
                {
                    block.fill(px);
                }
                continue;
            }
            for idx in span {
                let a = at(&self.alpha, idx).clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let key = (process_at(self, idx).map(f32::to_bits), a.to_bits());
                let px = match last {
                    Some((seen, px)) if seen == key && self.spots.is_empty() => px,
                    _ => convert(idx, a),
                };
                last = Some((key, px));
                if let (Some(px), Some(slot)) = (px, out.get_mut(idx)) {
                    *slot = px;
                }
            }
        }
    }

    /// [`Self::to_srgb_over_white`] through a soft-proof transform: each
    /// pixel's process ink converts through `proof` (CMYK tints in, sRGB in
    /// `[0, 1]` out), spot inks fold in after, and the medium is the
    /// profile's own paper (`[0, 0, 0, 0]` through the same transform).
    pub fn to_proofed_srgb(&self, proof: impl Fn([f32; 4]) -> [f32; 3]) -> Option<Pixmap> {
        let mut out = Pixmap::new(self.width, self.height)?;
        let paper = proof([0.0; 4]);
        for (idx, slot) in out.pixels_mut().iter_mut().enumerate() {
            let a = at(&self.alpha, idx).clamp(0.0, 1.0);
            let ink = proof(process_at(self, idx));
            let rgb = fold_spots_srgb(self, idx, ink);
            let [r, g, b] = std::array::from_fn::<u8, 3, _>(|i| {
                let (ink, sheet) = (
                    rgb.get(i).copied().unwrap_or_default(),
                    paper.get(i).copied().unwrap_or_default(),
                );
                round_to_u8(a.fused(ink, (1.0 - a) * sheet).clamp(0.0, 1.0) * 255.0)
            });
            if let Some(px) = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, 255) {
                *slot = px;
            }
        }
        Some(out)
    }

    /// Collapse the group to sRGB **keeping its own alpha** — the
    /// [`Self::to_srgb_over_white`] conversion with §11.4.7's media
    /// composite left out (`Pass 248.0`, `pdfcer_render::PageBackdrop::Transparent`).
    ///
    /// # Why a sibling and not a flag on the function above
    ///
    /// The two differ in exactly one term — `(1 − a)·W` — and that term is
    /// the whole defect an export-with-transparency must not contain. A
    /// shared pixel loop with `if transparent` inside it would put the
    /// term one refactor away from being applied on both branches; two
    /// functions whose bodies can be diffed cannot drift that way.
    ///
    /// # What the pixel holds
    ///
    /// The `Pixmap` is premultiplied, so the stored colour is `Cg·αg` where
    /// `Cg` is the ink converted through the same intent and spot fold as
    /// the opaque path (steps one and one-and-a-half there). A downstream
    /// PNG writer demultiplies. For a pixel with `αg = 0` the colour is
    /// zero, which is the only premultiplied value a transparent pixel can
    /// legally hold.
    ///
    /// # Returns
    ///
    /// `None` on the same allocation failure as [`Self::to_srgb_over_white`].
    pub fn to_srgb_transparent(&self) -> Option<Pixmap> {
        let mut out = Pixmap::new(self.width, self.height)?;
        let mut memo = SrgbMemo::new(self.intent);
        self.each_painted(out.pixels_mut(), |idx, a| {
            let rgb = memo.convert(process_at(self, idx));
            let rgb = fold_spots_srgb(self, idx, rgb);
            // Premultiply, and NOTHING else: no white, no `1 − a`.
            let q = |v: f32| round_to_u8(v.clamp(0.0, 1.0) * a * 255.0);
            let alpha = round_to_u8(a * 255.0);
            tiny_skia::PremultipliedColorU8::from_rgba(q(rgb[0]), q(rgb[1]), q(rgb[2]), alpha)
        });
        Some(out)
    }
}

/// Fold this pixel's spot colorants into an already-converted process
/// colour — **ISO 32000-2:2020 §10.8.3, "Separation simulation"**.
///
/// # The clause, in four steps, and where pdfcer sits in each
///
/// | step | ISO 32000-2 §10.8.3 | pdfcer |
/// |---|---|---|
/// | **a** | process the PDF as if separations were to be created for a *simulated device* with process colourants "and possibly spot colours" | the CMYK buffer plus [`CmykBuffer::spots`] IS that simulated device |
/// | **b** | convert each separation into "flat XYZ (no gamma)" over "a background matte of all white" | each [`SpotLut`] entry is that colorant alone on white — **but in sRGB, not linear XYZ**; see the deviation below |
/// | **c** | blend the separations into one result with a **multiply blend** | the `*` below |
/// | **d** | convert the result to the actual device colour space | already done for the process planes by the caller |
///
/// # Two deviations, disclosed rather than buried
///
/// **1. The multiply happens in sRGB, not in "flat XYZ (no gamma)".**
/// The phrase occurs **once in the entire standard** and is defined
/// nowhere; the corpus reading is linear-light CIE XYZ with no transfer
/// curve, and that reading is itself derived. Multiplying in sRGB makes
/// overlapping inks slightly lighter than a linear-light multiply would.
/// It is chosen because every other colour value in this buffer's
/// terminal path is already sRGB, and introducing a linearise → multiply
/// → re-encode round trip for spot planes alone would make two inks
/// interact differently depending on which was a process colorant — a
/// worse inconsistency than the one it fixes.
///
/// **2. The per-separation ink → colour map is the tint transform**, not
/// the colorant's own colorimetry. Step (b) does not say what the map
/// should be, and the register records that gap explicitly; a
/// `DestOutputProfile` or a `DeviceN` `/Colorants` entry would be better
/// evidence where present. The tint transform is what the document
/// itself supplies for every `Separation`, so it is the map that always
/// exists.
///
/// Neither deviation is a conformance failure: **§10.8 contains no
/// `shall` at all.** The whole clause is `may`/`should`, the algorithm
/// binds the RESULT rather than the METHOD, and not implementing
/// separation simulation is itself conformant.
///
/// # Why multiply is the right operator, in one sentence
///
/// Each LUT entry is a transmittance — what white paper looks like
/// through that ink at that tint — and light passing through two inks is
/// attenuated by both, which is a product. It is also **order-
/// independent**, which is why §10.8's silence on `/PrintingOrder` (a
/// `DeviceN` mixing hint) costs nothing here.
#[inline]
pub(super) fn fold_spots_srgb(buf: &CmykBuffer, idx: usize, mut rgb: [f32; 3]) -> [f32; 3] {
    for plane in &buf.spots {
        let Some(&tint) = plane.tint.get(idx) else {
            continue;
        };
        // No ink is multiplication's identity, and it is the common
        // case even on a page that HAS a spot roster -- a spot colorant
        // covers a fraction of a sheet. Skipping it keeps the collapse
        // near-free everywhere the ink is absent.
        if tint <= 0.0 {
            continue;
        }
        let ink = plane.lut.at(tint);
        rgb[0] *= ink[0];
        rgb[1] *= ink[1];
        rgb[2] *= ink[2];
    }
    rgb
}

/// The four process planes at `idx`, `[C, M, Y, K]`.
#[inline]
pub(super) fn process_at(buf: &CmykBuffer, idx: usize) -> [Chan; 4] {
    buf.planes.each_ref().map(|p| at(p, idx))
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod output_tests;
