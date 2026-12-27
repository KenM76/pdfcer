//! Spot-colour planes: the per-colorant tint planes, their look-up tables and the flattening counters.

use super::*;

/// One spot colorant's ink plane, plus the identity it is keyed on.
///
/// # The identity is the decoded name BYTE STRING, and nothing else
///
/// §8.6.6.4's device test consults *only* the colorant name — *"shall
/// determine whether the device has an available colorant corresponding to
/// the name"* — and §7.3.5 NOTE 4 makes names that differ in bytes distinct
/// names **even if they render identically**. No case folding and no Unicode
/// normalisation is specified anywhere.
///
/// So this is `Box<[u8]>` and comparison is `==` on the bytes. It is not a
/// `String`, and that is load-bearing rather than fastidious:
/// `pdfcer_render::color::Colorant::Named` carried a `String` built with
/// `from_utf8_lossy` until `Pass 210.0`, which maps **every** distinct
/// invalid byte sequence onto the same `U+FFFD` — so two different
/// colorants compared EQUAL. Harmless while nothing was keyed on a colorant
/// name; the moment a plane is keyed on one, two colliding names share an
/// ink plane and silently composite as one colour. It was fixed *before*
/// this work rather than during it, so the plane is not debugging that at
/// the same time.
///
/// Lossy decoding remains correct for *showing* a name to an operator. It is
/// never correct for deciding whether two names are the same.
#[derive(Debug, Clone)]
pub struct SpotPlane {
    /// The colorant name, exactly as the file spelled it after `#xx`
    /// decoding — the comparison form §7.3.5 specifies.
    pub colorant: Box<[u8]>,
    /// Subtractive tints, `0.0..=1.0`, `width × height`. `0.0` is no ink.
    pub tint: Vec<Chan>,
    /// This colorant's appearance, sampled once at plane-allocation time.
    pub lut: SpotLut,
}

/// Re-index a pixel's spot tints from a child buffer's roster into a
/// parent's, through the map [`CmykBuffer::spot_map_from`] built. A plane
/// with no parent slot contributes nothing; a parent slot no child plane
/// maps to stays `0.0`, which is the correct tint of a colorant the child
/// never painted.
#[inline]
pub(super) fn remap_spots(
    child: [Chan; crate::compositor::MAX_SPOTS],
    map: &[Option<usize>],
) -> [Chan; crate::compositor::MAX_SPOTS] {
    let mut out = [0.0; crate::compositor::MAX_SPOTS];
    for (from, to) in map.iter().enumerate() {
        if let (Some(to), Some(tint)) = (to, child.get(from))
            && let Some(slot) = out.get_mut(*to)
        {
            *slot = *tint;
        }
    }
    out
}

/// Entries in a [`SpotLut`].
///
/// 256 because a tint reaching this buffer has already been through an
/// `f32` pipeline but originates, overwhelmingly, as an 8-bit image sample
/// or a two-or-three-digit decimal operand; and because the table is
/// interpolated, so the sampling error of a smooth tint transform at this
/// density is far below the ~10-level residual the terminal CMYK→sRGB
/// conversion already carries. Doubling it would buy nothing measurable and
/// cost 3 KiB per plane.
pub const SPOT_LUT_SIZE: usize = 256;

/// A spot colorant's tint → sRGB curve, evaluated once per page.
///
/// # Why a table and not a function call
///
/// §8.6.6.4's tint transform is an arbitrary PDF function (§7.10) — a
/// sampled stream, an exponential, a stitching function, or a PostScript
/// calculator program. Evaluating one is not cheap, and the collapse runs
/// **once per pixel per plane**.
///
/// An 8.4 Mpx page (300 DPI, US Letter) carrying four spot colorants would
/// be **33.6 million** function evaluations at collapse time, for a
/// function of exactly **one scalar**. A tint is one number, so every such
/// transform is a 1-D curve and is fully captured by sampling it once.
///
/// Building the table at plane-allocation time also puts the cost where the
/// page pays it once, and — the part that matters for robustness — moves
/// every way a tint transform can *fail* out of the inner loop. A function
/// that refuses to evaluate does so 256 times at setup, not 8.4 million
/// times during collapse.
#[derive(Debug, Clone)]
pub struct SpotLut {
    /// sRGB in `0.0..=1.0`, indexed by tint × 255, as this colorant appears
    /// **alone on white paper**.
    ///
    /// "Alone on white" is ISO 32000-2 §10.8.3 step (b)'s *"background matte
    /// of all white"*, and it is what makes step (c)'s multiply the right
    /// combining operation: each entry is a transmittance through one ink,
    /// and inks laid over one another multiply.
    samples: Box<[[f32; 3]; SPOT_LUT_SIZE]>,
}

/// What a **process-space** paint does to the spot planes it does not name
/// (`Pass 238.0`).
///
/// ISO 32000-1 §11.7.3: *"every object paints every existing colour
/// component, both process and spot. Where no value has been explicitly
/// specified for a given component … a subtractive tint value of 0.0 shall
/// be assumed."* So a `DeviceGray` image over a spot backdrop **paints the
/// spot at 0.0** — knocks it out — unless overprint says otherwise, and
/// Table 149's *"any process colour space × spot colorant"* row says
/// exactly otherwise under `OP true`: `c_b`, in both overprint-mode columns.
///
/// The process channels of such a paint are `c_s` in every column, so an
/// ordinary composite already IS the overprint result for them; the spot
/// planes are the only thing overprint changes. This enum is that one
/// difference, expressed where the pixel is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotSource {
    /// Paint the source's spot tints — `0.0` for a process source, which
    /// knocks the backdrop's spots out. `OP false`, and every additive
    /// destination.
    Paint,
    /// Leave every spot plane exactly as the backdrop had it. Table 149's
    /// `c_b` for a process source under `OP true`.
    Preserve,
}

impl SpotLut {
    /// Build from a closure that renders this colorant at a given tint.
    ///
    /// The closure is called exactly [`SPOT_LUT_SIZE`] times, at evenly
    /// spaced tints from `0.0` to `1.0` **inclusive at both ends** — the
    /// endpoints matter more than the interior, since `0.0` (no ink) and
    /// `1.0` (solid) are the two tints real artwork uses most.
    pub fn build(mut render: impl FnMut(f32) -> [f32; 3]) -> Self {
        let mut samples = Box::new([[1.0_f32; 3]; SPOT_LUT_SIZE]);
        #[allow(clippy::cast_precision_loss)]
        for (i, slot) in samples.iter_mut().enumerate() {
            *slot = render(i as f32 / (SPOT_LUT_SIZE - 1) as f32);
        }
        Self { samples }
    }

    /// A LUT for a colorant whose appearance could not be determined:
    /// white at every tint, i.e. no visible contribution.
    ///
    /// **White, not black, and the choice is not arbitrary.** This value
    /// is multiplied into the page (§10.8.3 step (c)), and white is
    /// multiplication's identity — so an unrenderable colorant leaves the
    /// page exactly as it would have been. Black would paint a solid
    /// rectangle of ink nobody asked for, over content that is otherwise
    /// correct, which is the worse failure by a wide margin. Same argument
    /// `Colorant::None` makes for suppressing rather than painting white.
    #[cfg(test)]
    pub fn transparent() -> Self {
        Self {
            samples: Box::new([[1.0_f32; 3]; SPOT_LUT_SIZE]),
        }
    }

    /// This colorant's sRGB at `tint`, linearly interpolated between the
    /// two nearest samples.
    ///
    /// Interpolated rather than nearest-neighbour because a tint transform
    /// is a continuous curve and the artefact of quantising it is a visible
    /// step in a gradient — the one place a spot colorant's smoothness is
    /// most obvious, and the one place a shading will exercise every value
    /// between two samples.
    #[inline]
    #[must_use]
    pub fn at(&self, tint: f32) -> [f32; 3] {
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let pos = tint.clamp(0.0, 1.0) * (SPOT_LUT_SIZE - 1) as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let lo = pos.floor() as usize;
        let hi = lo.saturating_add(1).min(SPOT_LUT_SIZE.saturating_sub(1));
        #[allow(clippy::cast_precision_loss)]
        let f = pos - lo as f32;
        // `lo` is bounded by the clamp above, but `get` rather than `[]`
        // because `lib.rs` denies `indexing_slicing` crate-wide and a
        // proof-by-argument is not what that lint asks for.
        let (a, b) = match (self.samples.get(lo), self.samples.get(hi)) {
            (Some(a), Some(b)) => (a, b),
            _ => return [1.0, 1.0, 1.0],
        };
        [
            f.mul_add(b[0] - a[0], a[0]),
            f.mul_add(b[1] - a[1], a[1]),
            f.mul_add(b[2] - a[2], a[2]),
        ]
    }
}

/// Why a spot colorant got no plane of its own, for the per-reason
/// counters on `pdfcer_render::Diagnostics`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotRefusal {
    /// The roster already held [`crate::compositor::MAX_SPOTS`] planes.
    Roster,
    /// The plane would have taken the buffer past its byte ceiling.
    Ceiling,
    /// The allocator could not supply the plane.
    Allocation,
}

impl CmykBuffer {
    /// The plane index for `colorant`, allocating one if this page has not
    /// named it before.
    ///
    /// Returns `None` when no plane can be given — the roster is already at
    /// [`crate::compositor::MAX_SPOTS`], or one more page-sized plane would
    /// cross [`Self::max_bytes`], or the allocator refused. The caller must
    /// then fall back to flattening the colorant through its tint transform,
    /// which is what pdfcer did for every spot colorant before planes
    /// existed.
    ///
    /// # `None` is COUNTED, and counted once per distinct colorant
    ///
    /// [`Self::spots_flattened`] is incremented on the transition only, not
    /// on every paint, so the number answers *"how many of this page's inks
    /// lost their identity"* rather than *"how many drawing operations
    /// happened"*. Those are different questions and only the first is
    /// meaningful to an operator deciding whether to raise the ceiling.
    ///
    /// A refused colorant is recorded once by name, so a page that names
    /// five colorants with a roster of four reports `1`, not `1` per fill.
    ///
    /// # Why allocation can fail without being an error
    ///
    /// Same argument as [`Self::new`]'s ceiling: a page rendered with one
    /// ink flattened is a known, counted approximation pdfcer has shipped
    /// for its entire life. A failed render is a regression. So the ceiling
    /// produces a disclosure, never a refusal to draw.
    pub fn spot_index(&mut self, colorant: &[u8], lut: impl FnOnce() -> SpotLut) -> Option<usize> {
        // Byte equality, not a lossy-string one -- see `SpotPlane`.
        if let Some(found) = self
            .spots
            .iter()
            .position(|plane| &*plane.colorant == colorant)
        {
            return Some(found);
        }
        if self.spots.len() >= crate::compositor::MAX_SPOTS {
            note_flattened(self, colorant, SpotRefusal::Roster);
            return None;
        }
        let n = (self.width as usize).saturating_mul(self.height as usize);
        // The cost of the buffer as it would be AFTER this plane: four
        // process planes, alpha, and every spot plane including the new one.
        let planes_after = self.spots.len().saturating_add(6);
        let bytes_after = planes_after
            .checked_mul(core::mem::size_of::<Chan>())
            .and_then(|per_px| per_px.checked_mul(n));
        let Some(bytes_after) = bytes_after else {
            note_flattened(self, colorant, SpotRefusal::Ceiling);
            return None;
        };
        if bytes_after > self.max_bytes {
            note_flattened(self, colorant, SpotRefusal::Ceiling);
            return None;
        }
        let Some(tint) = try_planes(n) else {
            note_flattened(self, colorant, SpotRefusal::Allocation);
            return None;
        };
        // The closure runs ONLY here -- on the transition from "this page
        // has never named this colorant" to "it has a plane". A repeat
        // paint in the same colorant hits the `position` lookup above and
        // never evaluates a tint transform again, which is the whole
        // reason it is a closure rather than a parameter.
        self.spots.push(SpotPlane {
            colorant: colorant.into(),
            tint,
            lut: lut(),
        });
        self.spots.len().checked_sub(1)
    }

    /// This page's spot colorants and their tints at one pixel, in plane
    /// order, for the ink probe.
    ///
    /// The name is decoded lossily **for display only** — this is a
    /// diagnostic line an operator reads, not an identity comparison. The
    /// authoritative key stays the raw bytes in [`SpotPlane::colorant`];
    /// §7.3.5 NOTE 4 makes byte-differing names distinct, and a lossy
    /// decode maps every invalid sequence onto one `U+FFFD`. That split —
    /// bytes to compare, lossy to show — is the same one
    /// `crate::color::Colorant` makes and is deliberate in both.
    pub fn spot_roster_at(&self, idx: usize) -> Vec<(String, f32)> {
        self.spots
            .iter()
            .map(|plane| {
                (
                    String::from_utf8_lossy(&plane.colorant).into_owned(),
                    plane.tint.get(idx).copied().unwrap_or(0.0),
                )
            })
            .collect()
    }

    /// How many of this page's spot colorants are painting natively.
    ///
    /// Read by the interpreter to decide whether overprint can still be
    /// skipped — see `Interpreter::overprint_would_change`. Non-zero on
    /// 1.4 % of a 4,023-file corpus, so the branch it feeds is almost
    /// never taken.
    pub fn spot_plane_count(&self) -> usize {
        self.spots.len()
    }

    /// How many distinct spot colorants lost their identity to the roster
    /// cap or the memory ceiling. See [`Self::spot_index`].
    pub fn spots_flattened(&self) -> u64 {
        self.spots_flattened.len() as u64
    }

    /// How many of [`Self::spots_flattened`] were refused for `reason`.
    pub fn spots_flattened_for(&self, reason: SpotRefusal) -> u64 {
        self.spots_flattened
            .iter()
            .filter(|(_, r)| *r == reason)
            .count() as u64
    }

    /// The colorant name occupying plane `index`, for diagnostics.
    #[cfg(test)]
    pub fn spot_colorant(&self, index: usize) -> Option<&[u8]> {
        self.spots.get(index).map(|plane| &*plane.colorant)
    }

    /// This page's plates: the four process inks, then the spot roster in
    /// plane order, names as the file spells them.
    pub fn ink_names(&self) -> Vec<String> {
        crate::process::PROCESS_INKS
            .iter()
            .map(|n| (*n).to_owned())
            .chain(
                self.spots
                    .iter()
                    .map(|p| String::from_utf8_lossy(&p.colorant).into_owned()),
            )
            .collect()
    }

    /// Leave the named plates off by zeroing their tints, for a separation
    /// preview (pdfcer-render's `SeparationPreview`). Returns how many plates were
    /// zeroed and the names that matched none.
    pub fn hide_inks(&mut self, names: &[String]) -> (usize, Vec<String>) {
        let mut hidden: usize = 0;
        let mut unmatched = Vec::new();
        for name in names {
            let process = crate::process::PROCESS_INKS.iter().position(|p| p == name);
            let plane = match process {
                Some(i) => self.planes.get_mut(i),
                None => self
                    .spots
                    .iter_mut()
                    .find(|s| String::from_utf8_lossy(&s.colorant) == name.as_str())
                    .map(|s| &mut s.tint),
            };
            match plane {
                Some(tints) => {
                    tints.fill(0.0);
                    hidden = hidden.saturating_add(1);
                }
                None => unmatched.push(name.clone()),
            }
        }
        (hidden, unmatched)
    }
}

/// This pixel's spot tints, padded to [`crate::compositor::MAX_SPOTS`].
///
/// Entries past the page's roster stay `0.0`, which is not padding in
/// the "meaningless filler" sense: `0.0` **is** the tint of a colorant
/// this page never named, so the pad value is the correct value and
/// every arithmetic path over the array is right without a length
/// check. That is the whole reason [`PixelCmyk::s`] is a fixed array
/// rather than a slice.
#[inline]
pub(super) fn read_spots(buf: &CmykBuffer, idx: usize) -> [Chan; crate::compositor::MAX_SPOTS] {
    let mut out = [0.0; crate::compositor::MAX_SPOTS];
    for (slot, plane) in out.iter_mut().zip(buf.spots.iter()) {
        *slot = at(&plane.tint, idx);
    }
    out
}

/// Record `colorant` as flattened, once per distinct name; the first
/// refusal's reason is the one kept.
pub(super) fn note_flattened(buf: &mut CmykBuffer, colorant: &[u8], reason: SpotRefusal) {
    if !buf.spots_flattened.iter().any(|(c, _)| &**c == colorant) {
        buf.spots_flattened.push((colorant.into(), reason));
    }
}
