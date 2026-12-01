//! A transform that keeps each stroked path's line width (G344).
//!
//! `line_width` and the dash pattern are user-space lengths (§8.4.3.2,
//! §8.4.3.6), so a `q <cm> … Q` wrap scales them with the geometry, and
//! unevenly under a non-uniform scale. Rewriting the path's construction
//! operands under the matrix instead moves the geometry and leaves the
//! stroke state alone. That works for any affine matrix: §8.5.2.1's `re` is
//! `m l l l h`, so a rectangle under a rotation or shear is respelled as
//! those four segments.

use super::super::decompose::{ImageSource, PathObject, VectorObject};
use super::super::geometry::{Matrix, Point};
use super::{Splice, emit_op, emit_q_cm, local_matrix, object_ctm, ops_in_range};
use crate::content::ContentStream;
use crate::vector::VectorEditError;

/// One selected object's transform: its byte span, captured CTM, the
/// page-space matrix, and its position in the caller's selection.
pub(super) struct SpanJob<'a> {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) obj: &'a VectorObject,
    pub(super) matrix: Matrix,
    pub(super) position: usize,
}

/// The splices for one object, and whether its line width changed when the
/// caller asked to keep it.
///
/// With `keep` false this is the plain `q <cm> … Q` wrap. With `keep` true
/// a stroked path whose local matrix changes lengths is rewritten in place;
/// any other object that the matrix would thicken or thin (a form XObject,
/// whose content may stroke, or a path whose run holds an operator the
/// rewrite cannot carry) is wrapped and reported.
pub(super) fn span_edits(
    content: &ContentStream,
    job: &SpanJob<'_>,
    keep: bool,
    not_kept: &mut Vec<usize>,
) -> Result<Vec<Splice>, VectorEditError> {
    let local = local_matrix(object_ctm(job.obj), job.matrix)?;
    if keep && scales_lengths(local) {
        match job.obj {
            VectorObject::Path(p) if p.style.stroke => {
                if let Some(edits) = operand_edits(content, p, local) {
                    return Ok(edits);
                }
                not_kept.push(job.position);
            }
            VectorObject::Image(i) if matches!(i.source, ImageSource::Form) => {
                not_kept.push(job.position);
            }
            _ => {}
        }
    }
    Ok(vec![
        (job.start, job.start, emit_q_cm(local)),
        (job.end, job.end, b" Q".to_vec()),
    ])
}

/// The operator-facing sentence for `count` objects whose width moved.
pub(super) fn not_kept_disclosure(count: usize) -> String {
    format!(
        "{count} object(s) could not keep their line weight: they were scaled \
         by a cm wrap, so their stroke scaled with them"
    )
}

/// Whether `m`'s linear part changes some length, i.e. is not a rotation
/// or reflection.
fn scales_lengths(m: Matrix) -> bool {
    const EPS: f64 = 1e-9;
    let x = m.a.mul_add(m.a, m.b * m.b);
    let y = m.c.mul_add(m.c, m.d * m.d);
    let dot = m.a.mul_add(m.c, m.b * m.d);
    (x - 1.0).abs() > EPS || (y - 1.0).abs() > EPS || dot.abs() > EPS
}

/// The path's construction operands mapped by `m`, or `None` when its run
/// holds anything but construction, clipping and painting operators, or an
/// operand count the operator does not take.
fn operand_edits(content: &ContentStream, obj: &PathObject, m: Matrix) -> Option<Vec<Splice>> {
    let mut edits = Vec::new();
    for item in ops_in_range(content, obj.tokens.start, obj.tokens.end) {
        let keyword = item.keyword(&content.buf)?;
        let nums = item.nums();
        let bytes = match keyword {
            b"m" | b"l" if nums.len() == 2 => emit_op(&map_points(&nums, m), keyword),
            b"c" if nums.len() == 6 => emit_op(&map_points(&nums, m), keyword),
            b"v" | b"y" if nums.len() == 4 => emit_op(&map_points(&nums, m), keyword),
            b"re" => rect(&nums, m)?,
            b"h" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n"
            | b"W" | b"W*" => continue,
            _ => return None,
        };
        edits.push((item.byte_start(), item.byte_end(), bytes));
    }
    Some(edits)
}

fn map_points(nums: &[f64], m: Matrix) -> Vec<f64> {
    nums.as_chunks::<2>()
        .0
        .iter()
        .flat_map(|&[x, y]| {
            let p = m.map_point(Point::new(x, y));
            [p.x, p.y]
        })
        .collect()
}

/// `re` under `m`: still an `re` when `m` keeps axes aligned, otherwise its
/// §8.5.2.1 equivalent `m l l l h`.
fn rect(nums: &[f64], m: Matrix) -> Option<Vec<u8>> {
    let [x, y, w, h] = *nums else {
        return None;
    };
    if m.b == 0.0 && m.c == 0.0 {
        let o = m.map_point(Point::new(x, y));
        return Some(emit_op(&[o.x, o.y, m.a * w, m.d * h], b"re"));
    }
    let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    let mut out = Vec::new();
    for (i, (cx, cy)) in corners.into_iter().enumerate() {
        let p = m.map_point(Point::new(cx, cy));
        let op: &[u8] = if i == 0 { b"m" } else { b"l" };
        out.extend_from_slice(&emit_op(&[p.x, p.y], op));
        out.push(b' ');
    }
    out.push(b'h');
    Some(out)
}
