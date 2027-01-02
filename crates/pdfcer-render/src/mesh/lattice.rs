//! Type 5 — lattice-form Gouraud-shaded triangle mesh (ISO 32000-2
//! §8.7.4.5.6, `MSH21`/`MSH22`).

use super::{BitReader, MeshRefusal, Params, ShadeContext, TriangleList, native};
use crate::color::ColorDiagnostics;
use crate::limits_reached::Limit;

/// What one type 5 stream parsed to.
pub(super) struct Lattice {
    pub(super) triangles: TriangleList,
    /// The row count *m* inferred from the stream length (`MSH21`).
    pub(super) rows: usize,
    /// `Some(s)` when the lattice had more vertices than `cap` and only
    /// every `s`-th row and column, plus the last of each, was kept.
    pub(super) step: Option<usize>,
    /// The vertex count the lattice was held to.
    pub(super) cap: super::RecordCap,
}

/// An upper bound on the bytes one stored vertex costs: its point and the
/// widest shade, plus its authored components and two indexed triangles
/// when the space splits cells.
fn vertex_bytes(p: &Params, splits: bool) -> usize {
    let base = std::mem::size_of::<[f32; 2]>() + std::mem::size_of::<super::Shade>();
    let split = p.ncomp * std::mem::size_of::<f32>() + 2 * std::mem::size_of::<[u32; 3]>();
    base + if splits { split } else { 0 }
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
/// A lattice past its record cap ([`Params::record_cap`]) or whose
/// triangles exceed `max_mesh_triangles`, the cap type 4 and patch meshes
/// also keep, is decimated evenly rather than
/// cut off after its first rows: the whole lattice is drawn, coarser, and
/// the caller discloses the step. Skipped records are stepped over without
/// decoding, so the work stays bounded by the kept vertices.
///
/// Each kept vertex is stored once. The triangles are read from the
/// lattice unless the space splits them ([`native`]), when they are
/// indexed in `MSH22`'s order with their pieces in place.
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
    let splits = native::splits(p, cx);
    let (record_cap, step) = thinning(p, splits, records, (rows, k));
    let cap = record_cap.n;
    let s = step.unwrap_or(1);
    let wanted = |i: usize, n: usize| i.is_multiple_of(s) || i + 1 == n;
    let cols = (0..k).filter(|&j| wanted(j, k)).count();

    let mut comps = Vec::new();
    let mut list = TriangleList::new();
    // The authored components of each stored vertex, only when they split.
    let mut authored: Vec<f32> = Vec::new();
    let mut seen = 0;
    while r.remaining() >= record_bits && list.vertex_count() < cap {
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
        let Some(v) = p.read_vtx(r, cx, diag, &mut comps) else {
            *truncated = true;
            break;
        };
        r.align();
        if list.push_vertex(xy, v.shade).is_none() {
            *truncated = true;
            break;
        }
        if splits {
            authored.extend_from_slice(v.components());
        }
    }
    if r.remaining() > 0 && r.remaining() < record_bits {
        *truncated = true;
    }

    let width = if step.is_some() { cols } else { k };
    let m = list.vertex_count() / width;
    if !list.vertex_count().is_multiple_of(width) || (step.is_some() && !records.is_multiple_of(k))
    {
        // A partial final row. MSH-N2 leaves this undefined; pdfcer keeps
        // the whole rows and discloses the remainder.
        *truncated = true;
    }
    if m < 2 {
        return Err(MeshRefusal::NoCompleteRecord);
    }
    if splits {
        split_cells(&mut list, &authored, (m, width), p, cx, diag, truncated);
    } else {
        list.set_lattice(width, m);
    }
    list.shrink_to_fit();
    Ok(Lattice {
        triangles: list,
        rows,
        step,
        cap: record_cap,
    })
}

/// Index `list`'s `m` × `width` lattice cell by cell in `MSH22`'s order,
/// splitting each triangle in the shading's space.
fn split_cells(
    list: &mut TriangleList,
    authored: &[f32],
    (m, width): (usize, usize),
    p: &Params,
    cx: ShadeContext<'_>,
    diag: &mut ColorDiagnostics,
    truncated: &mut bool,
) {
    let n = p.ncomp;
    let at = |list: &TriangleList, i: usize| -> Option<native::Vertex> {
        let (xy, shade) = list.vertex(i)?;
        let comps = authored.get(i * n..(i + 1) * n)?;
        Some((xy, native::Vtx::stored(shade, comps, u32::try_from(i).ok())))
    };
    // MSH22, verbatim: for 0 ≤ i ≤ m−2 and 0 ≤ j ≤ k−2,
    //   (V_i,j , V_i,j+1 , V_i+1,j)  and  (V_i,j+1 , V_i+1,j , V_i+1,j+1)
    for i in 0..m - 1 {
        for j in 0..width - 1 {
            let a = i * width + j;
            let (Some(va), Some(vb), Some(vc), Some(vd)) = (
                at(list, a),
                at(list, a + 1),
                at(list, a + width),
                at(list, a + width + 1),
            ) else {
                continue;
            };
            if !native::push(list, [va, vb, vc], p, cx, diag)
                || !native::push(list, [vb, vc, vd], p, cx, diag)
            {
                *truncated = true;
                return;
            }
        }
    }
}

/// Vertices kept along a side of `n` when every `s`-th one and the last are.
const fn kept(n: usize, s: usize) -> usize {
    if n == 0 {
        0
    } else {
        (n - 1) / s + 1 + !(n - 1).is_multiple_of(s) as usize
    }
}

/// The vertex cap of an `m` × `k` lattice of `records` vertices, and the
/// step it is thinned by when it is past that cap or `max_mesh_triangles`.
fn thinning(
    p: &Params,
    splits: bool,
    records: usize,
    (rows, k): (usize, usize),
) -> (super::RecordCap, Option<usize>) {
    let mut record_cap = p.record_cap(vertex_bytes(p, splits));
    let cap = record_cap.n;
    let tris = p.limits.mesh_triangles();
    let fits = |m: usize, w: usize| m.saturating_mul(w) <= cap && triangles(m, w) <= tris;
    let step = (records > cap || !fits(rows, k)).then(|| step_for(rows, k, fits));
    if step.is_some() && records <= cap {
        record_cap.limit = Some(Limit::MeshTriangles);
    }
    (record_cap, step)
}

/// Triangles an `m` × `w` lattice paints (`MSH22`: two per cell).
const fn triangles(m: usize, w: usize) -> usize {
    2usize
        .saturating_mul(m.saturating_sub(1))
        .saturating_mul(w.saturating_sub(1))
}

/// The smallest step from 2 whose kept `m` × `k` lattice `fits`.
fn step_for(m: usize, k: usize, fits: impl Fn(usize, usize) -> bool) -> usize {
    let mut s = 2;
    while s < m.max(k) && !fits(kept(m, s), kept(k, s)) {
        s += 1;
    }
    s
}

#[cfg(test)]
mod tests {
    const MAX_RECORDS: usize = 1_000_000;
    use super::*;

    #[test]
    fn the_step_keeps_both_ends_and_fits_the_ceiling() {
        assert_eq!(kept(3000, 3), 1001);
        assert_eq!(kept(10, 3), 4);
        let fits = |m: usize, w: usize| m * w <= MAX_RECORDS;
        let s = step_for(3000, 3000, fits);
        assert!(kept(3000, s) * kept(3000, s) <= MAX_RECORDS);
        assert!(kept(3000, s - 1) * kept(3000, s - 1) > MAX_RECORDS || s == 2);
    }

    #[test]
    fn the_step_also_fits_the_triangle_cap() {
        let s = step_for(3000, 3000, |m, w| triangles(m, w) <= 4_000_000);
        assert!(triangles(kept(3000, s), kept(3000, s)) <= 4_000_000);
        assert!(triangles(kept(3000, s - 1), kept(3000, s - 1)) > 4_000_000);
        assert_eq!(triangles(2, 2), 2);
    }
}
