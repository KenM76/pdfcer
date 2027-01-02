//! Type 4 — free-form Gouraud-shaded triangle mesh (ISO 32000-1
//! §8.7.4.5.5).

use super::{BitReader, MeshRefusal, Params, ShadeContext, TriangleList, native};
use crate::color::ColorDiagnostics;

/// Type 4 — free-form Gouraud-shaded triangle mesh (§8.7.4.5.5).
///
/// Implements the state machine of `MSH16`–`MSH19` exactly as the RAG
/// derives it. The relabelling after a nonzero flag is **not** a guess: the
/// clause fixes two invariants — stream order (`va` before `vb` before
/// `vc`) and *"side `vab` is assumed to be shared with a preceding
/// triangle"* — and only one assignment satisfies both.
///
/// ```text
/// f = 0  read two MORE vertices, whose own flags are read and DISCARDED
///        (MSH16: "ignored", not absent — a parser that skips their flag
///         field desynchronises the whole stream)
/// f = 1  new triangle (vb, vc, vd), sharing side vbc
/// f = 2  new triangle (va, vc, vd), sharing side vac
/// f = 3  not legal for type 4 (MSH8) — treated as the end of usable data
/// ```
pub(super) fn parse_type4(
    r: &mut BitReader<'_>,
    p: &Params,
    cx: ShadeContext<'_>,
    diag: &mut ColorDiagnostics,
    truncated: &mut bool,
) -> Result<TriangleList, MeshRefusal> {
    let record_bits = p.vertex_bits(true);
    let mut comps = Vec::new();
    let mut tris = TriangleList::new();
    // The rolling (va, vb, vc) of MSH19.
    let mut state: Option<[native::Vertex; 3]> = None;

    let mut read = |r: &mut BitReader<'_>, tris: &mut TriangleList, diag: &mut _| {
        read_vertex(r, p, cx, diag, &mut comps, tris)
    };

    while r.remaining() >= record_bits && tris.len() < p.limits.mesh_triangles() {
        let Some((flag, v)) = read(r, &mut tris, diag) else {
            *truncated = true;
            break;
        };
        let next = match flag {
            0 => {
                // MSH16: at least two more vertices follow, and their edge
                // flags are ignored. If they are not both there the stream
                // ends on an incomplete triangle — MSH20's sole "an error
                // occurs", which MSH-N2 makes a product decision: keep what
                // completed, discard the tail, disclose the discard.
                let Some((_, v2)) = read(r, &mut tris, diag) else {
                    *truncated = true;
                    break;
                };
                let Some((_, v3)) = read(r, &mut tris, diag) else {
                    *truncated = true;
                    break;
                };
                [v, v2, v3]
            }
            1 | 2 => {
                let Some([a, b, c]) = state else {
                    // A nonzero flag with no preceding triangle. Nothing to
                    // share an edge with; the record is consumed and
                    // dropped rather than guessed at.
                    *truncated = true;
                    continue;
                };
                if flag == 1 { [b, c, v] } else { [a, c, v] }
            }
            // MSH8: a flag of 3 is not type 4; stop rather than invent.
            _ => {
                *truncated = true;
                break;
            }
        };
        if !native::push(&mut tris, next, p, cx, diag) {
            *truncated = true;
            break;
        }
        state = Some(next);
    }

    if r.remaining() > 0 && r.remaining() < record_bits {
        *truncated = true;
    }
    if tris.is_empty() {
        return Err(MeshRefusal::NoCompleteRecord);
    }
    tris.shrink_to_fit();
    Ok(tris)
}

/// Read one type 4 vertex record (flag, point, colour) and store the
/// vertex, so the triangles sharing it under flags 1 and 2 share the one
/// copy. `None` when the stream ends inside the record.
fn read_vertex(
    r: &mut BitReader<'_>,
    p: &Params,
    cx: ShadeContext<'_>,
    diag: &mut ColorDiagnostics,
    comps: &mut Vec<f32>,
    tris: &mut TriangleList,
) -> Option<(u8, native::Vertex)> {
    let flag = r.read(p.bpf)? as u8 & 3;
    let xy = p.read_point(r)?;
    let mut v = (xy, p.read_vtx(r, cx, diag, comps)?);
    // MSH12: the padded unit for types 4 and 5 is exactly one vertex,
    // and this is normative rather than inferred.
    r.align();
    native::store(tris, &mut v)?;
    Some((flag, v))
}
