//! Stroke parameters a decomposed path carries: the line dash pattern
//! (ISO 32000-2 §8.4.3.6, `d` and `/ExtGState /D`) and the page-space
//! measures of a path's stroke under its CTM.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use pdfcer_geom::geometry::Matrix;
use pdfcer_model::content::{ContentToken, ContentTokenKind};
use pdfcer_model::object::Object;
use pdfcer_model::writer::content::emit_number;

use crate::decompose::PathObject;

/// A line dash pattern (§8.4.3.6): alternating dash and gap lengths, and how
/// far into the pattern stroking starts. Both in the object's user space.
///
/// The default — an empty array, phase 0 — is a solid line (Table 52).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dash {
    /// Dash and gap lengths, alternating, starting with a dash. An odd-length
    /// array cycles with the roles swapping each pass.
    pub array: Vec<f64>,
    /// Distance into the pattern at which stroking begins.
    pub phase: f64,
}

impl Dash {
    /// A dash pattern from its array and phase.
    ///
    /// ```
    /// use pdfcer_vector::stroke::Dash;
    /// let d = Dash::new(vec![3.0, 2.0], 0.0);
    /// assert!(!d.is_solid());
    /// assert!(Dash::default().is_solid());
    /// ```
    #[must_use]
    pub const fn new(array: Vec<f64>, phase: f64) -> Self {
        Self { array, phase }
    }

    /// Whether this pattern strokes a solid line: an empty array.
    #[must_use]
    pub fn is_solid(&self) -> bool {
        self.array.is_empty()
    }

    /// The §8.4.3.6 rule: finite, nonnegative and, unless empty, not all zero.
    /// The error is the reason, for the caller's own error type.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn check(&self) -> Result<(), &'static str> {
        let bad = Err;
        if !self.phase.is_finite() {
            return bad("the dash phase must be a finite number");
        }
        if self.array.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return bad("dash lengths must be finite and nonnegative");
        }
        if !self.array.is_empty() && self.array.iter().all(|v| *v == 0.0) {
            return bad("dash lengths must not all be zero (use an empty array for solid)");
        }
        Ok(())
    }

    /// Every length multiplied by `k`.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn scaled(&self, k: f64) -> Self {
        Self::new(self.array.iter().map(|v| v * k).collect(), self.phase * k)
    }

    /// `[a b …] phase d `.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    pub fn emit(&self, out: &mut Vec<u8>) {
        out.push(b'[');
        for (i, v) in self.array.iter().enumerate() {
            if i > 0 {
                out.push(b' ');
            }
            emit_number(out, *v);
        }
        out.extend_from_slice(b"] ");
        emit_number(out, self.phase);
        out.extend_from_slice(b" d ");
    }
}

/// The `d` operator's operands: an array of numbers and a number.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn dash_from_operands(operands: &[ContentToken]) -> Option<Dash> {
    let [array, phase] = operands else {
        return None;
    };
    let ContentTokenKind::Operand(Object::Array(items)) = &array.kind else {
        return None;
    };
    let ContentTokenKind::Operand(phase) = &phase.kind else {
        return None;
    };
    dash_from_parts(items, phase)
}

/// An `/ExtGState /D` value, `[[array] phase]`, its members already resolved.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn dash_from_parts(items: &[Object], phase: &Object) -> Option<Dash> {
    let array = items
        .iter()
        .map(Object::as_number)
        .collect::<Option<Vec<f64>>>()?;
    Some(Dash::new(array, phase.as_number()?))
}

/// A scalar page-space scale estimate for a CTM — the square root of the
/// absolute determinant (the geometric-mean linear scale). Used to map a
/// user-space line width into page space for stroke proximity. A
/// degenerate/non-finite CTM yields a harmless 1.0.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn ctm_scale(ctm: Matrix) -> f64 {
    let d = ctm.determinant().abs();
    if d.is_finite() && d > 0.0 {
        d.sqrt()
    } else {
        1.0
    }
}

impl PathObject {
    /// Page-space points per user-space unit of this path's stroke: the
    /// square root of the CTM's absolute determinant, the geometric mean of
    /// its two axis scales. Exact under a uniform scale and rotation (see
    /// [`Self::stroke_scale_is_uniform`]); 1 for a degenerate CTM. The same
    /// measure the stroke hit-test widens by.
    #[must_use]
    pub fn stroke_scale(&self) -> f64 {
        ctm_scale(self.ctm)
    }

    /// Whether the CTM scales both axes alike with no shear, so the stroke
    /// has one width in page space. When it does not, the width in points
    /// varies with direction and [`Self::stroke_scale`] is its geometric mean.
    #[must_use]
    pub fn stroke_scale_is_uniform(&self) -> bool {
        let m = self.ctm;
        let (x, y) = (m.a.hypot(m.b), m.c.hypot(m.d));
        let tol = 1e-9 * x.max(y);
        (x - y).abs() <= tol && (m.a * m.c + m.b * m.d).abs() <= tol * x.max(y)
    }

    /// [`Self::line_width`] in page-space points.
    #[must_use]
    pub fn line_width_pt(&self) -> f64 {
        self.line_width * self.stroke_scale()
    }

    /// [`Self::dash`] in page-space points.
    #[must_use]
    pub fn dash_pt(&self) -> Dash {
        self.dash.scaled(self.stroke_scale())
    }
}
