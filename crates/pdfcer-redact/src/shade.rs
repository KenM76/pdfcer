//! The `sh` paint (ISO 32000-1 §8.7.4.2): a shading fills the current clip,
//! so one whose clip box meets a region is cut by clipping the regions out.

use super::{ContentTokenKind, Edit, Object, RegionBox, Surgeon, emit_box, vector};

impl Surgeon<'_> {
    /// `sh`: a shading paints the whole current clip. When the clip's box
    /// meets a region, a type 2–3 shading is cut by clipping the regions
    /// out; any other is an un-redacted residual.
    pub(super) fn shading_op(&mut self, op: &crate::content::Operation<'_>, buf: &[u8]) {
        let clip = self.clip_bbox.unwrap_or((
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::INFINITY,
        ));
        let hit: Vec<RegionBox> = self
            .regions
            .iter()
            .filter(|r| {
                r.min_x < clip.2 && clip.0 < r.max_x && r.min_y < clip.3 && clip.1 < r.max_y
            })
            .copied()
            .collect();
        if hit.is_empty() {
            return;
        }
        match self.cut_shading(op, buf, &hit) {
            Some(bytes) => {
                let (start, end) = op.byte_range();
                self.edits.push(Edit { start, end, bytes });
                self.shadings_cut += 1;
            }
            None => self.shadings_intersecting += 1,
        }
    }

    /// The replacement for a type 2–3 `sh` whose clip meets `hit`: the
    /// original operation inside `q … Q`, preceded by one even-odd clip per
    /// region — an outer box (the clip box, or a large box when unclipped,
    /// grown to cover the region) with the region as a hole, both mapped
    /// into the current user space. Successive `W*` intersect (§8.5.4), so
    /// the paint covers the current clip minus every region. `None` for
    /// any other shading type, an unresolvable name, or a singular CTM.
    fn cut_shading(
        &self,
        op: &crate::content::Operation<'_>,
        buf: &[u8],
        hit: &[RegionBox],
    ) -> Option<Vec<u8>> {
        let name = op.operands.first().and_then(|t| match &t.kind {
            ContentTokenKind::Operand(o) => o.as_name(),
            _ => None,
        })?;
        let shadings = self
            .resources
            .get(b"Shading")
            .map(|o| self.doc.resolve(o))
            .and_then(Object::as_dict)?;
        let shading = match self.doc.resolve(shadings.get(name.as_bytes())?) {
            Object::Dict(d) => d,
            Object::Stream(st) => &st.dict,
            _ => return None,
        };
        let kind = shading.get(b"ShadingType").and_then(Object::as_int)?;
        if !matches!(kind, 2 | 3) {
            return None;
        }
        let inv = vector::invert(self.ctm)?;
        let (start, end) = op.byte_range();
        let original = buf.get(start..end)?;
        let (x0, y0, x1, y1) = self.clip_bbox.unwrap_or((-1.0e6, -1.0e6, 1.0e6, 1.0e6));
        let mut out = b"q\n".to_vec();
        for r in hit {
            let outer = (
                x0.min(r.min_x) - 1.0,
                y0.min(r.min_y) - 1.0,
                x1.max(r.max_x) + 1.0,
                y1.max(r.max_y) + 1.0,
            );
            emit_box(&mut out, inv, outer);
            emit_box(&mut out, inv, (r.min_x, r.min_y, r.max_x, r.max_y));
            out.extend_from_slice(b"W* n\n");
        }
        out.extend_from_slice(original);
        out.extend_from_slice(b"\nQ");
        Some(out)
    }
}
