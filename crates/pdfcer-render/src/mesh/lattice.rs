//! Type 5 — lattice-form Gouraud-shaded triangle mesh (ISO 32000-2
//! §8.7.4.5.6, `MSH21`/`MSH22`).

use super::{BitReader, MeshRefusal, Params, ShadeContext, Triangle, native};
use crate::color::ColorDiagnostics;

/// What one type 5 stream parsed to.
pub(super) struct Lattice {
    pub(super) triangles: Vec<Triangle>,
    /// The row count *m* inferred from the stream length (`MSH21`).
    pub(super) rows: usize,
    /// `Some(s)` when the lattice had more than `MAX_RECORDS` vertices and
    /// only every `s`-th row and column, plus the last of each, was kept.
    pub(super) step: Option<usize>,
}

/// Parse a type 5 stream with `k` vertices per row.
///
/// Two facts make this the type most often mis-parsed:
///
/// * **There is no edge flag** (`MSH7`), so a record that would have been
///   byte-aligned as a type 4 record often is not as a type 5 one — and
///   the per-vertex padding rule (`MSH12`) still applies.
/// * **The row count *m* is not in the dictionary.** It is inferred from
///   the stream length, and pdfcer discloses the inference and any partial
///   final row rather than silently rounding.
///
/// A lattice past `MAX_RECORDS` vertices is decimated evenly rather than
/// cut off after its first rows: the whole lattice is drawn, coarser, and
/// the caller discloses the step. Skipped records are stepped over without
/// decoding, so the work stays bounded by the kept vertices.
pub(super) fn parse_type5(
    r: &mut BitReader<'_>,
    p: &Params,
    k: usize,
    cx: ShadeContext<'_>,
    diag: &mut ColorDiagnostics,
    truncated: &mut bool,
) -> Result<Lattice, MeshRefusal> {
    let record_bits = p.vertex_bits(false);
    let stride = record_bits.div_ceil(8) * 8;
    let records = r.remaining().checked_div(stride).unwrap_or(0);
    let rows = records / k;
    let cap = p.limits.mesh_records();
    let step = (records > cap).then(|| step_for(rows, k, cap));
    let s = step.unwrap_or(1);
    let wanted = |i: usize, n: usize| i.is_multiple_of(s) || i + 1 == n;
    let cols = (0..k).filter(|&j| wanted(j, k)).count();

    let mut comps = Vec::new();
    let mut verts: Vec<native::Vertex> = Vec::new();
    let mut seen = 0;
    while r.remaining() >= record_bits && verts.len() < cap {
        let (i, j) = (seen / k, seen % k);
        seen += 1;
        if step.is_some() && !(wanted(i, rows) && wanted(j, k)) {
            r.skip(stride);
            continue;
        }
        let Some(xy) = p.read_point(r) else {
            *truncated = true;
            break;
        };
        let Some(shade) = p.read_vtx(r, cx, diag, &mut comps) else {
            *truncated = true;
            break;
        };
        r.align();
        verts.push((xy, shade));
    }
    if r.remaining() > 0 && r.remaining() < record_bits {
        *truncated = true;
    }

    let width = if step.is_some() { cols } else { k };
    let m = verts.len() / width;
    if !verts.len().is_multiple_of(width) || (step.is_some() && !records.is_multiple_of(k)) {
        // A partial final row. MSH-N2 leaves this undefined; pdfcer keeps
        // the whole rows and discloses the remainder.
        *truncated = true;
    }
    if m < 2 {
        return Err(MeshRefusal::NoCompleteRecord);
    }

    // MSH22, verbatim: for 0 ≤ i ≤ m−2 and 0 ≤ j ≤ k−2,
    //   (V_i,j , V_i,j+1 , V_i+1,j)  and  (V_i,j+1 , V_i+1,j , V_i+1,j+1)
    let mut triangles = Vec::with_capacity(2 * (m - 1) * (width - 1));
    for (row, next) in verts
        .chunks_exact(width)
        .zip(verts.chunks_exact(width).skip(1))
    {
        for (top, bottom) in row.windows(2).zip(next.windows(2)) {
            let (&[a, b], &[c, d]) = (top, bottom) else {
                continue;
            };
            native::push(&mut triangles, [a, b, c], p, cx, diag);
            native::push(&mut triangles, [b, c, d], p, cx, diag);
        }
    }
    Ok(Lattice {
        triangles,
        rows,
        step,
    })
}

/// Vertices kept along a side of `n` when every `s`-th one and the last are.
const fn kept(n: usize, s: usize) -> usize {
    if n == 0 {
        0
    } else {
        (n - 1) / s + 1 + !(n - 1).is_multiple_of(s) as usize
    }
}

/// The smallest even step that brings an `m` × `k` lattice within
/// `cap` records.
fn step_for(m: usize, k: usize, cap: usize) -> usize {
    let mut s = 2;
    while s < m.max(k) && kept(m, s).saturating_mul(kept(k, s)) > cap {
        s += 1;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::super::MAX_RECORDS;
    use super::*;

    #[test]
    fn the_step_keeps_both_ends_and_fits_the_ceiling() {
        assert_eq!(kept(3000, 3), 1001);
        assert_eq!(kept(10, 3), 4);
        let s = step_for(3000, 3000, MAX_RECORDS);
        assert!(kept(3000, s) * kept(3000, s) <= MAX_RECORDS);
        assert!(kept(3000, s - 1) * kept(3000, s - 1) > MAX_RECORDS || s == 2);
    }
}
