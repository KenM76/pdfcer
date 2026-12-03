//! A widget's free turn, read back from its appearance stream's `/Matrix`
//! (ISO 32000-1 §8.10.1 Table 95, §12.5.6.19 Table 189).
//!
//! `/MK /R` states only quarter turns, so any other angle lives in the
//! appearance `/Matrix` on top of it; the form reader and the turn verb both
//! recover it here. Workspace-internal: `pdfcer-core` re-exports nothing from
//! this module.

// Moved from pdfcer-core unchanged (decision 230); its arithmetic predates
// the lint and is baselined debt in tools/panic-allows-baseline.txt.
#![allow(clippy::arithmetic_side_effects)]

use pdfcer_geom::geometry::Matrix;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};

/// Below this, two angles in degrees are the same angle.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub const ANGLE_EPS: f64 = 1e-6;

/// A widget's free turn as read from its normal appearance.
#[derive(Debug, Clone, Copy)]
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub struct FreeTurn {
    /// Counterclockwise degrees on top of the quarter turn, in (-180, 180].
    pub degrees: f64,
    /// The widget's logical size in the `/Rect` frame (before the quarter
    /// turn's width/height swap): what `/Rect` would be with no free angle.
    pub w: f64,
    pub h: f64,
}

/// `degrees` reduced into (-180, 180].
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn normalise(degrees: f64) -> f64 {
    let r = degrees.rem_euclid(360.0);
    if r > 180.0 { r - 360.0 } else { r }
}

/// Whether `degrees` is a multiple of 90 (zero included).
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn is_quarter(degrees: f64) -> bool {
    (degrees / 90.0 - (degrees / 90.0).round()).abs() * 90.0 < ANGLE_EPS
}

/// Whether `m`'s linear part is a pure rotation (orthonormal, no mirror).
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn is_rotation(m: Matrix) -> bool {
    (m.a - m.d).abs() < 1e-6 && (m.b + m.c).abs() < 1e-6 && (m.a.hypot(m.b) - 1.0).abs() < 1e-6
}

/// The stream ids in a widget's `/AP` `/N`, `/R` and `/D`, normal first,
/// each once: the order [`free_turn_of`]'s "first stream" is taken in.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn appearance_streams_of<G: ObjectGraph + ?Sized>(graph: &G, dict: &Dict) -> Vec<ObjId> {
    let Some(Object::Dict(ap)) = dict.get(b"AP").map(|o| graph.resolve(o)) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    let mut take = |o: &Object| {
        if let Object::Reference(id) = o
            && matches!(graph.value(*id), Some(Object::Stream(_)))
            && !ids.contains(id)
        {
            ids.push(*id);
        }
    };
    for key in [b"N", b"R", b"D"] {
        match ap.get(key) {
            Some(o @ Object::Reference(_)) if !matches!(graph.resolve(o), Object::Dict(_)) => {
                take(o);
            }
            Some(o) => {
                if let Object::Dict(states) = graph.resolve(o) {
                    states.iter().for_each(|(_, v)| take(v));
                }
            }
            None => {}
        }
    }
    ids
}

/// A widget's free turn read from its first appearance stream's `/Matrix`,
/// or `None` when that stream is upright in its `/MK /R` frame, is not a
/// pure rotation, or has no `/BBox`. A remainder that is itself a multiple
/// of 90 is a producer's quarter turn, not a free turn. `rotation` is the
/// widget's `/MK /R` as the file states it.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn free_turn_of<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &Dict,
    rotation: Option<i64>,
) -> Option<FreeTurn> {
    let id = *appearance_streams_of(graph, dict).first()?;
    let Some(Object::Stream(stream)) = graph.value(id) else {
        return None;
    };
    let m = read_matrix(graph, &stream.dict);
    let bbox = read_rect_array(graph, stream.dict.get(b"BBox")?)?;
    if !is_rotation(m) {
        return None;
    }
    let quarter = rotation.map_or(0, |r| r.rem_euclid(360));
    // Rounded so a 30 written comes back 30, not 29.999999999999996.
    let free = (normalise(m.b.atan2(m.a).to_degrees() - quarter as f64) * 1e9).round() / 1e9;
    if is_quarter(free) {
        return None;
    }
    let (bw, bh) = ((bbox[2] - bbox[0]).abs(), (bbox[3] - bbox[1]).abs());
    let (w, h) = if quarter == 90 || quarter == 270 {
        (bh, bw)
    } else {
        (bw, bh)
    };
    Some(FreeTurn {
        degrees: free,
        w,
        h,
    })
}

/// Read a form XObject's `/Matrix` (Table 97), defaulting to identity.
///
/// Table 97 makes `/Matrix` optional with an identity default, so an absent
/// key is the ordinary case and not a defect. A malformed one -- wrong arity
/// or a non-numeric element -- also yields identity rather than a refusal:
/// this is read on the way to composing a rotation, and refusing to rotate
/// because a producer wrote a five-element matrix would lose the operation to
/// defend a value pdfcer is about to overwrite anyway.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn read_matrix<G: ObjectGraph + ?Sized>(graph: &G, dict: &Dict) -> Matrix {
    let identity = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };
    let Some(Object::Array(items)) = dict.get(b"Matrix").map(|o| graph.resolve(o)) else {
        return identity;
    };
    if items.len() != 6 {
        return identity;
    }
    let mut v = [0.0f64; 6];
    for (slot, item) in v.iter_mut().zip(items.iter()) {
        match graph.resolve(item).as_number() {
            Some(n) => *slot = n,
            None => return identity,
        }
    }
    Matrix {
        a: v[0],
        b: v[1],
        c: v[2],
        d: v[3],
        e: v[4],
        f: v[5],
    }
}

/// Read a four-number rectangle array (each element possibly indirect) as
/// `[x0, y0, x1, y1]` (not normalised — the caller's fit handles corner
/// order). `None` when it is not four numbers.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn read_rect_array<G: ObjectGraph + ?Sized>(graph: &G, obj: &Object) -> Option<[f64; 4]> {
    let arr = graph.resolve(obj).as_array()?;
    let nums: Vec<f64> = arr
        .iter()
        .filter_map(|o| graph.resolve(o).as_number())
        .collect();
    match nums.as_slice() {
        &[a, b, c, d] => Some([a, b, c, d]),
        _ => None,
    }
}
