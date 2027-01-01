//! The extraction walk's affine matrix, carried in `f32` and in `f64`.
//!
//! The `f32` half is what the walk has always computed in, and every
//! published `f32` value is read from it, so those are unchanged to the
//! bit. The `f64` half composes the same operands unnarrowed and feeds
//! [`PreciseGlyph`] and the provenance `*64` matrices.

use super::PreciseGlyph;

/// A 2-D affine transform in PDF's row-vector convention:
/// `[a b 0 / c d 0 / e f 1]` (§8.3.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Matrix {
    pub(super) a: f32,
    pub(super) b: f32,
    pub(super) c: f32,
    pub(super) d: f32,
    pub(super) e: f32,
    pub(super) f: f32,
    /// The same transform, `[a b c d e f]`, composed in `f64`.
    hi: [f64; 6],
}

impl Matrix {
    /// The identity transform.
    pub(super) const IDENTITY: Self = Self::from_array([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// `[a b c d e f]`; the `f32` half is each operand narrowed.
    #[allow(clippy::cast_possible_truncation)]
    pub(super) const fn from_array(hi: [f64; 6]) -> Self {
        Self {
            a: hi[0] as f32,
            b: hi[1] as f32,
            c: hi[2] as f32,
            d: hi[3] as f32,
            e: hi[4] as f32,
            f: hi[5] as f32,
            hi,
        }
    }

    /// Six operands as a matrix; `None` for any other count.
    pub(super) fn from_slice(v: &[f64]) -> Option<Self> {
        <[f64; 6]>::try_from(v).ok().map(Self::from_array)
    }

    /// §9.4.4's `[Tfs·Th 0 0 Tfs 0 Ts]`, from the walk's `f32` text state.
    pub(super) fn text_params(size: f32, h_scale: f32, rise: f32) -> Self {
        let (s, h, r) = (f64::from(size), f64::from(h_scale), f64::from(rise));
        Self {
            a: size * h_scale,
            b: 0.0,
            c: 0.0,
            d: size,
            e: 0.0,
            f: rise,
            hi: [s * h, 0.0, 0.0, s, 0.0, r],
        }
    }

    /// `self × other`, in PDF's order — `self` applies first.
    pub(super) fn mul(self, other: Self) -> Self {
        let (m, o) = (self.hi, other.hi);
        Self {
            a: self.a * other.a + self.b * other.c,
            b: self.a * other.b + self.b * other.d,
            c: self.c * other.a + self.d * other.c,
            d: self.c * other.b + self.d * other.d,
            e: self.e * other.a + self.f * other.c + other.e,
            f: self.e * other.b + self.f * other.d + other.f,
            hi: [
                m[0] * o[0] + m[1] * o[2],
                m[0] * o[1] + m[1] * o[3],
                m[2] * o[0] + m[3] * o[2],
                m[2] * o[1] + m[3] * o[3],
                m[4] * o[0] + m[5] * o[2] + o[4],
                m[4] * o[1] + m[5] * o[3] + o[5],
            ],
        }
    }

    /// A pure translation; the `f32` half is each offset narrowed.
    pub(super) const fn translate(tx: f64, ty: f64) -> Self {
        Self::from_array([1.0, 0.0, 0.0, 1.0, tx, ty])
    }

    /// A translation along x whose `f32` half is `lo` as given, for a
    /// displacement the walk computes in `f32` arithmetic.
    pub(super) const fn translate_x(lo: f32, hi: f64) -> Self {
        let mut m = Self::translate(hi, 0.0);
        m.e = lo;
        m
    }

    /// The magnitude of the transformed unit x vector — how much one
    /// unit of horizontal text space measures in user space.
    pub(super) fn x_scale(self) -> f32 {
        self.a.hypot(self.b)
    }

    /// The magnitude of the transformed unit y vector.
    pub(super) fn y_scale(self) -> f32 {
        self.c.hypot(self.d)
    }

    /// The **direction** of the transformed unit x vector, as a unit
    /// vector — the half of the x basis that [`Self::x_scale`] throws
    /// away.
    ///
    /// # Why this exists (`Pass 139.0`)
    ///
    /// [`Self::x_scale`] and [`Self::y_scale`] reduce the two basis
    /// vectors of the text rendering matrix (§9.4.4) to their
    /// **magnitudes**, and every consumer downstream then has no choice
    /// but to assume the direction was `(1, 0)`. That assumption is true
    /// of virtually every word-processor page and **false of every CAD
    /// title block**, which stamps its source path with
    /// `Tm = [0 1 -1 0 e f]` — ordinary horizontal-mode text placed by a
    /// rotated matrix, not §9.7.4.3 vertical writing mode.
    ///
    /// Publishing the direction beside the magnitude is what lets
    /// [`super::layout`] measure its gap thresholds along the line's own
    /// axis instead of the page's. See
    /// [`ExtractedGlyph::direction`](super::ExtractedGlyph::direction).
    ///
    /// # The degenerate case
    ///
    /// A zero-length x basis (`Tf 0`, or a singular CTM) has no
    /// direction. `(1.0, 0.0)` is returned so that every ratio
    /// comparison downstream stays finite and reduces to the historical
    /// page-axis behaviour, rather than propagating a `NaN` into a
    /// caller's hit test.
    pub(super) fn x_unit(self) -> (f32, f32) {
        let len = self.a.hypot(self.b);
        if len.is_finite() && len > 1e-9 {
            (self.a / len, self.b / len)
        } else {
            (1.0, 0.0)
        }
    }

    /// This matrix as PDF's 6-element `[a b c d e f]` row-vector array
    /// (§8.3.3) — the form [`GlyphProvenance`] carries for the surgery.
    pub(super) const fn to_array(self) -> [f32; 6] {
        [self.a, self.b, self.c, self.d, self.e, self.f]
    }

    /// `[a b c d e f]` in `f64`.
    pub(super) const fn to_array64(self) -> [f64; 6] {
        self.hi
    }

    /// The `f64` placement of a glyph whose text rendering matrix is
    /// `self`: origin, size, and the advance of displacement `tx` (§9.4.4)
    /// under `tm_ctm` (`Tm × CTM`), as a length.
    pub(super) fn placement(self, tm_ctm: Self, tx: f64) -> PreciseGlyph {
        let (t, l) = (self.hi, tm_ctm.hi);
        PreciseGlyph::new(t[4], t[5], tx.abs() * l[0].hypot(l[1]), t[2].hypot(t[3]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_multiplication_follows_pdf_row_vector_convention() {
        // Translate then scale: the translation is scaled too.
        let t = Matrix::translate(10.0, 0.0);
        let s = Matrix::from_array([2.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
        let m = t.mul(s);
        assert!((m.e - 20.0).abs() < 1e-6);
        assert!((m.a - 2.0).abs() < 1e-6);
        assert_eq!(m.to_array64(), [2.0, 0.0, 0.0, 2.0, 20.0, 0.0]);
    }

    #[test]
    fn scales_measure_transformed_unit_vectors() {
        let m = Matrix::from_array([3.0, 4.0, 0.0, 5.0, 0.0, 0.0]);
        assert!((m.x_scale() - 5.0).abs() < 1e-6);
        assert!((m.y_scale() - 5.0).abs() < 1e-6);
    }

    /// The `f64` half keeps what the `f32` half rounds away near the far
    /// edge of an A1 sheet.
    #[test]
    fn the_f64_half_is_not_rounded_to_the_f32_grid() {
        let m = Matrix::translate(0.1234, 0.0).mul(Matrix::translate(2383.0, 0.0));
        assert_eq!(m.to_array64()[4], 2383.1234);
        assert!((f64::from(m.e) - 2383.1234).abs() > 1e-5);
    }
}
