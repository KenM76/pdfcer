//! The colour at a mesh vertex or patch corner, and its interpolation.

use crate::gstate::Rgb;
use crate::shading::ColorRamp;

/// Colour carried at one mesh vertex or patch corner.
///
/// # Why this is an enum rather than always-`Rgb`
///
/// `MSH14`, clause 3, and it is a **correctness** distinction rather than a
/// storage one. With a `/Function` present the file gives one parametric
/// `t` per vertex, and the standard says interpolation happens **in `t`**:
///
/// > "All linear interpolation within the triangle mesh shall be done using
/// > the `t` values. After interpolation, the results shall be passed to the
/// > function(s)…"
///
/// So the correct answer is `f(lerp(t₀, t₁))` and the wrong one is
/// `lerp(f(t₀), f(t₁))`. For a non-linear `/Function` — which is the whole
/// reason the entry exists — those differ visibly. Resolving `t` to a
/// colour at parse time would silently commit to the wrong one, and the
/// mistake would look like a slightly-off gradient rather than like a bug.
///
/// A mesh is uniformly one variant or the other; the parser never mixes
/// them. [`lerp`](Shade::lerp) still handles a mismatch rather than
/// panicking, by returning the first operand — a defensive branch that
/// should be unreachable, not a semantic.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shade {
    /// `n` colour components, already through the shading's `/ColorSpace`
    /// and into sRGB, with **no colorants to keep** — the mesh had no
    /// `/Function` and its colour space is additive.
    Rgb(Rgb),
    /// The same, but the space **was** subtractive, so the authored ink is
    /// carried alongside the converted value.
    ///
    /// # Why both, rather than the ink alone
    ///
    /// The two are needed at different times and neither can be recovered
    /// from the other. `rgb` is what an additive page composites with, and
    /// deriving it from `cmyk` at paint time would run the conversion once
    /// per **pixel** instead of once per **vertex**. `cmyk` is what an ink
    /// page composites with, and deriving it from `rgb` is the exact round
    /// trip this variant exists to avoid — `CMYK → sRGB` is many-to-one, so
    /// the ink that comes back is not the ink that left.
    ///
    /// Carrying both also makes the sRGB path **byte-identical** to what it
    /// was before this variant existed, which is the property that let this
    /// ship without re-blessing every mesh test.
    ///
    /// # Interpolation happens in BOTH, independently
    ///
    /// [`lerp`](Shade::lerp) moves `rgb` and `cmyk` separately and linearly,
    /// so a triangle's interior is *not* the conversion of the interpolated
    /// ink, nor the interpolation of converted values — each space is
    /// interpolated in itself. That is deliberate: §8.7.4.5.5 interpolates
    /// *colour*, and a mesh's colour is stated in its own `/ColorSpace`, so
    /// the ink path interpolating ink is the faithful reading. The sRGB
    /// path keeps interpolating sRGB because that is what it already did
    /// and because changing it would alter every additive mesh render for
    /// no defect.
    ///
    /// A consequence worth stating rather than discovering: on a mesh whose
    /// conversion is non-linear, the two paths differ in the interior even
    /// though they agree at every vertex. Both are defensible; the spec
    /// picks neither.
    Ink {
        /// The converted value, for an additive destination.
        rgb: Rgb,
        /// The authored colorants, for a subtractive one.
        cmyk: [f32; 4],
    },
    /// [`Shade::Ink`] in a `Separation`/`DeviceN` space that names a spot
    /// colorant, carrying the **authored** half too (`Pass 393.0`): the
    /// process tints the operands named and one tint per spot, in the order
    /// of the shading's spot colorants. `cmyk` stays the flattened tint
    /// transform output, for a page that cannot plate the spots; `process`
    /// and `spots` are used only when every spot has a plane, so a spot
    /// never lands twice. Interpolated linearly like the other fields.
    Spot {
        /// The converted value, for an additive destination.
        rgb: Rgb,
        /// The flattened colorants (spots folded into process).
        cmyk: [f32; 4],
        /// The authored process tints; `0.0` where the space names none.
        process: [f32; 4],
        /// The authored spot tints; slots past the space's count are `0.0`.
        spots: [f32; MAX_SPOTS],
    },
    /// The parametric `t` of `MSH14`, still unevaluated. Resolved through
    /// [`ColorRamp::at`] — or [`ColorRamp::at_cmyk`] — **after**
    /// interpolation.
    Parametric(f32),
}

/// The spot-plane ceiling, local for [`Shade::Spot`]'s field type.
pub(super) const MAX_SPOTS: usize = crate::compositor::MAX_SPOTS;

/// Componentwise `a + f(b - a)`.
fn lerp_n<const N: usize>(a: [f32; N], b: [f32; N], f: f32) -> [f32; N] {
    let mut out = a;
    for (o, b) in out.iter_mut().zip(b) {
        *o = f.mul_add(b - *o, *o);
    }
    out
}

/// Componentwise barycentric blend of three arrays.
pub(super) fn bary_n<const N: usize>(
    w: [f32; 3],
    a: [f32; N],
    b: [f32; N],
    c: [f32; N],
) -> [f32; N] {
    let mut out = a;
    for ((o, b), c) in out.iter_mut().zip(b).zip(c) {
        *o = w[0].mul_add(*o, w[1].mul_add(b, w[2] * c));
    }
    out
}

impl Shade {
    /// Interpolate between two shades, `f` running 0 → `self`, 1 → `other`.
    #[must_use]
    pub(crate) fn lerp(self, other: Self, f: f32) -> Self {
        match (self, other) {
            (Self::Rgb(a), Self::Rgb(b)) => Self::Rgb(Rgb {
                r: f.mul_add(b.r - a.r, a.r),
                g: f.mul_add(b.g - a.g, a.g),
                b: f.mul_add(b.b - a.b, a.b),
            }),
            (Self::Ink { rgb: ra, cmyk: ca }, Self::Ink { rgb: rb, cmyk: cb }) => Self::Ink {
                rgb: Rgb {
                    r: f.mul_add(rb.r - ra.r, ra.r),
                    g: f.mul_add(rb.g - ra.g, ra.g),
                    b: f.mul_add(rb.b - ra.b, ra.b),
                },
                cmyk: [
                    f.mul_add(cb[0] - ca[0], ca[0]),
                    f.mul_add(cb[1] - ca[1], ca[1]),
                    f.mul_add(cb[2] - ca[2], ca[2]),
                    f.mul_add(cb[3] - ca[3], ca[3]),
                ],
            },
            (
                Self::Spot {
                    rgb: ra,
                    cmyk: ca,
                    process: pa,
                    spots: sa,
                },
                Self::Spot {
                    rgb: rb,
                    cmyk: cb,
                    process: pb,
                    spots: sb,
                },
            ) => Self::Spot {
                rgb: Rgb {
                    r: f.mul_add(rb.r - ra.r, ra.r),
                    g: f.mul_add(rb.g - ra.g, ra.g),
                    b: f.mul_add(rb.b - ra.b, ra.b),
                },
                cmyk: lerp_n(ca, cb, f),
                process: lerp_n(pa, pb, f),
                spots: lerp_n(sa, sb, f),
            },
            (Self::Parametric(a), Self::Parametric(b)) => Self::Parametric(f.mul_add(b - a, a)),
            // Unreachable by construction — a mesh is parametric or it is
            // not, decided once from `/Function`'s presence, and within the
            // non-parametric branch a mesh's colour space either yields
            // colorants for every vertex or for none (see
            // [`MeshColorants`]). Kept total rather than `unreachable!()`
            // because a panic in a renderer reached from a malformed file is
            // a worse failure than a wrong pixel, and this branch cannot
            // produce a wrong pixel without the parser already having
            // produced a mixed mesh.
            (a, _) => a,
        }
    }

    /// Resolve to sRGB, consulting `ramp` for the parametric form.
    ///
    /// Returns `None` where the ramp has a hole (the `/Function` failed at
    /// that sample) or where a parametric mesh reached paint with no ramp
    /// at all. Both leave the pixel unpainted, which is the same treatment
    /// [`crate::shading`] gives a ramp hole in an analytic shading.
    #[must_use]
    pub(crate) fn resolve(self, ramp: Option<&ColorRamp>) -> Option<Rgb> {
        match self {
            Self::Rgb(c) | Self::Ink { rgb: c, .. } | Self::Spot { rgb: c, .. } => Some(c),
            Self::Parametric(t) => ramp?.at(t),
        }
    }

    /// Resolve to **authored colorants**, the ink twin of [`Self::resolve`].
    ///
    /// # `None` here must never be answered by converting
    ///
    /// A caller that gets `None` has to paint through [`Self::resolve`] and
    /// let the sRGB bridge do its work — it must **not** convert the sRGB
    /// value back to ink and pretend that is the authored value. The whole
    /// reason this method exists is that the converted value cannot answer
    /// the question, and a fallback that converts would reintroduce exactly
    /// the round trip the ink path removes, while making the counter that
    /// measures the round trip read zero.
    ///
    /// This is the same contract [`ColorRamp::at_cmyk`] states, for the same
    /// reason, and the two are worded alike deliberately.
    #[must_use]
    pub(crate) fn resolve_cmyk(self, ramp: Option<&ColorRamp>) -> Option<[f32; 4]> {
        match self {
            Self::Ink { cmyk, .. } | Self::Spot { cmyk, .. } => Some(cmyk),
            Self::Parametric(t) => ramp?.at_cmyk(t),
            Self::Rgb(_) => None,
        }
    }

    /// Resolve to the **authored** process and spot tints, for a paint that
    /// deposits each spot into its own plane (`Pass 393.0`) — the twin of
    /// [`ColorRamp::at_authored`]. `None` for a shade with no spot half, or
    /// at a ramp hole; the no-conversion contract of [`Self::resolve_cmyk`]
    /// applies.
    #[must_use]
    pub(crate) fn resolve_authored(
        self,
        ramp: Option<&ColorRamp>,
    ) -> Option<([f32; 4], [f32; MAX_SPOTS])> {
        match self {
            Self::Spot { process, spots, .. } => Some((process, spots)),
            Self::Parametric(t) => {
                let (process, tints) = ramp?.at_authored(t)?;
                let mut spots = [0.0; MAX_SPOTS];
                for (slot, tint) in spots.iter_mut().zip(tints) {
                    *slot = *tint;
                }
                Some((process, spots))
            }
            Self::Rgb(_) | Self::Ink { .. } => None,
        }
    }
}
