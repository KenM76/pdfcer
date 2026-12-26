//! Text shows with no measurable font (ARCHITECTURE.md §5).
//!
//! A `Tf` whose `/Font` resource is missing or unreadable leaves the
//! surgeon with no widths, so glyph boxes cannot be computed. A viewer may
//! still paint the string with a substitute font, so under a region that is
//! recoverable content. On a page with any region a show without a font is
//! removed whole unless its origin is finite and its generous extent (below)
//! meets no region:
//!
//! - the origin is (0, Ts) in text space mapped by
//!   `Trm = [Tfs·Th 0 0 Tfs 0 Ts] × Tm × CTM` (ISO 32000-1 §9.4.4);
//! - the extent is a square of half-side `L·(1 + (|Tc| + |Tw|)/|Tfs|) + 1`
//!   text-space units around that origin, `L` being the string's bytes plus
//!   `Σ|kern|/1000` for a `TJ`: no glyph advances more than 1 em per byte,
//!   and the square covers every writing direction and the glyph's height.
//!
//! Region export runs the same rule over its outside bands, so a show is
//! kept only when its extent lies wholly inside the exported region.
//! Removed shows are counted in `Gaps::unmeasured`. The removed op leaves
//! the line moves `'` and `"` perform (and the `Tw`/`Tc` `"` sets).

use super::{ContentTokenKind, Edit, Mat, Object, ShowKind, Surgeon, aabb, emit_num, gaps};
use crate::content::Operation;

impl Surgeon<'_> {
    /// When no font is in force, remove `op` (a `Tj`, `'`, `"` or, with
    /// `kind` `None`, a `TJ`) if it could reach a region. Returns whether
    /// the show was without a font, so the caller stops either way.
    pub(super) fn unmeasured_show(&mut self, op: &Operation<'_>, kind: Option<ShowKind>) -> bool {
        if self.font.is_some() {
            return false;
        }
        if self.regions.is_empty() {
            return true;
        }
        let length = op
            .operands
            .iter()
            .filter_map(|t| match &t.kind {
                ContentTokenKind::Operand(o) => Some(o),
                _ => None,
            })
            .map(show_length)
            .sum::<f64>();
        let size = self.tf_size.abs();
        let extra = if size > 0.0 {
            (self.tc.abs() + self.tw.abs()) / size
        } else {
            0.0
        };
        let r = length * (1.0 + extra) + 1.0;
        let params = Mat {
            a: self.tf_size * self.th,
            b: 0.0,
            c: 0.0,
            d: self.tf_size,
            e: 0.0,
            f: self.trise,
        };
        let trm = params.mul(self.tm.mul(self.ctm));
        let corners = [
            trm.apply(-r, -r),
            trm.apply(r, -r),
            trm.apply(-r, r),
            trm.apply(r, r),
        ];
        if gaps::hit(self.regions, aabb(&corners)).is_none() {
            return true;
        }
        let mut bytes = Vec::new();
        match kind {
            Some(ShowKind::Quote) => bytes.extend_from_slice(b"T*"),
            Some(ShowKind::DoubleQuote) => {
                if let [aw, ac] = Self::nums(op.operands).as_slice() {
                    emit_num(&mut bytes, *aw);
                    bytes.extend_from_slice(b" Tw ");
                    emit_num(&mut bytes, *ac);
                    bytes.extend_from_slice(b" Tc ");
                }
                bytes.extend_from_slice(b"T*");
            }
            Some(ShowKind::Tj) | None => {}
        }
        let (start, end) = op.byte_range();
        self.edits.push(Edit { start, end, bytes });
        self.ops_edited += 1;
        self.gaps.unmeasured += 1;
        true
    }
}

/// A show operand's length in em: string bytes, plus `|kern|/1000` for each
/// `TJ` number.
fn show_length(o: &Object) -> f64 {
    match o {
        Object::String(s) => s.len() as f64,
        Object::Array(items) => items
            .iter()
            .map(|i| match i {
                Object::String(s) => s.len() as f64,
                other => other.as_number().map_or(0.0, |v| v.abs() / 1000.0),
            })
            .sum(),
        _ => 0.0,
    }
}
