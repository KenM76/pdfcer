//! The region geometry the redaction interpreter works in: the §8.3.3
//! affine transform and the axis-aligned region box.

use pdfcer_model::page_tree::Rect;

/// A 2-D affine transform in PDF's row-vector convention
/// `[a b 0 / c d 0 / e f 1]` (§8.3.3), in `f64` for interpreter
/// precision.
#[derive(Debug, Clone, Copy)]
pub struct Mat {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Default for Mat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat {
    pub(crate) const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// `self × other`, PDF order — `self` applies first.
    pub(crate) fn mul(self, o: Self) -> Self {
        Self {
            a: self.a * o.a + self.b * o.c,
            b: self.a * o.b + self.b * o.d,
            c: self.c * o.a + self.d * o.c,
            d: self.c * o.b + self.d * o.d,
            e: self.e * o.a + self.f * o.c + o.e,
            f: self.e * o.b + self.f * o.d + o.f,
        }
    }

    /// A pure translation by `(tx, ty)`.
    pub(crate) const fn translate(tx: f64, ty: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: tx,
            f: ty,
        }
    }

    /// Transform a point (row-vector convention).
    pub(crate) fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }
}

/// A rectangular redaction region in default user space (the AABB of one
/// /Redact quad or /Rect — orientation is irrelevant for a removal mask,
/// so quads are reduced to bounds per the RAG's guidance).
#[derive(Debug, Clone, Copy)]
pub struct RegionBox {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl RegionBox {
    /// The box a page-space rectangle covers.
    pub(crate) fn from_rect(r: Rect) -> Self {
        Self {
            min_x: r.llx,
            min_y: r.lly,
            max_x: r.urx,
            max_y: r.ury,
        }
    }

    /// AABB overlap (touch counts — the over-redaction bias).
    pub(crate) fn intersects(self, min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> bool {
        self.min_x <= max_x && min_x <= self.max_x && self.min_y <= max_y && min_y <= self.max_y
    }
}
