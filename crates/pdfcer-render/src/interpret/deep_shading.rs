//! `sh` and shading patterns on the deep-zoom route: the shading re-laid
//! relative to the raster by [`crate::shading::deep`] before it is painted.

use super::Interpreter;
use crate::canvas::Canvas;
use crate::gstate::Mat64;
use crate::shading::Shading;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;
use tiny_skia::Transform;

/// `shading`, loaded from `obj`, and its device → shading-space map,
/// re-laid relative to the raster when `to_device` (shading space →
/// device) needs the deep route; both returned unchanged otherwise.
pub(super) fn deep_shading(
    it: &Interpreter<'_>,
    shading: Shading,
    obj: &Object,
    to_device: Mat64,
    to_target: Transform,
) -> (Shading, Transform) {
    if !to_device.needs_precise_paths() {
        return (shading, to_target);
    }
    let icc =
        crate::image::IccContext::managed(&it.icc, it.conversion(it.gs.current.rendering_intent));
    let bridges = icc.bridges_for(&shading.color_space);
    let src = crate::shading::deep::Source {
        doc: it.doc,
        obj,
        policy: it.policy,
        bridges: &bridges,
    };
    crate::shading::deep::rebased(&shading, &src, to_device).unwrap_or((shading, to_target))
}

/// [`deep_shading`] for a shading pattern: pattern space → device
/// is the pattern's `/Matrix` then the base CTM (§8.7.3.1), in `f64`.
pub(super) fn deep_pattern_shading(
    it: &Interpreter<'_>,
    shading: Shading,
    (obj, pattern): (&Object, &Dict),
    to_target: Transform,
) -> (Shading, Transform) {
    let to_device = pattern_matrix64(it.doc, pattern).post_concat(it.base_ctm64);
    deep_shading(it, shading, obj, to_device, to_target)
}

/// `sh`'s paint region: the clip's device bounds, or the whole canvas
/// when there is no clip (Table 77).
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(super) fn sh_region(it: &Interpreter<'_>, canvas: &Canvas<'_>) -> (i32, i32, i32, i32) {
    match it.gs.current.clip_bbox {
        Some((l, t, r, b)) => (
            l.floor() as i32,
            t.floor() as i32,
            r.ceil() as i32,
            b.ceil() as i32,
        ),
        None => (0, 0, canvas.width() as i32, canvas.height() as i32),
    }
}

/// A pattern's `/Matrix` in `f64`, read as [`super::pattern_matrix`] reads
/// it: identity unless it holds exactly six numbers.
fn pattern_matrix64(doc: &DocumentView<'_>, dict: &Dict) -> Mat64 {
    let nums: Vec<f64> = dict
        .get(b"Matrix")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|o| doc.resolve(o).as_number())
                .collect()
        })
        .unwrap_or_default();
    match nums.as_slice() {
        &[a, b, c, d, e, f] => Mat64::from_row(a, b, c, d, e, f),
        _ => Mat64::IDENTITY,
    }
}
