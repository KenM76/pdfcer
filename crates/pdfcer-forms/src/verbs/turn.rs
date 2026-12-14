//! A widget's free turn, as a redraw reads it (§12.5.5, Table 189 `/MK /R`).

use pdfcer_annot::widget_frame::{FreeTurn, free_turn_of};
use pdfcer_model::object::Object;
use pdfcer_session::session::SessionCore;

use crate::forms;

/// `v` with float noise around 0 and ±1 removed, so a turn back to 0 writes
/// the quarter-turn matrix the redraw path writes.
#[must_use]
pub fn snap(v: f64) -> f64 {
    for t in [0.0, 1.0, -1.0] {
        if (v - t).abs() < 1e-9 {
            return t;
        }
    }
    v
}

/// The linear part of a rotation by `degrees`, as a `/Matrix`.
#[must_use]
pub fn rotation_matrix(degrees: f64) -> [f64; 6] {
    let (s, c) = degrees.to_radians().sin_cos();
    [snap(c), snap(s), snap(-s), snap(c), 0.0, 0.0]
}

/// The widget's free turn, or `None` when its normal appearance is
/// upright in its quarter-turn frame (or is not a pure rotation, or has
/// no `/BBox`). A free angle that is itself a multiple of 90 is not a
/// free turn: that is a producer's quarter turn, and `/MK /R` governs it.
#[must_use]
pub fn free_turn(core: &SessionCore, widget: &forms::Widget) -> Option<FreeTurn> {
    match core.value(widget.id) {
        Some(Object::Dict(dict)) => free_turn_of(core, dict, widget.rotation),
        _ => None,
    }
}

/// The `/Rect`-frame size a redraw of a turned widget draws at, instead
/// of `/Rect`'s (which bounds the turned artwork).
#[must_use]
pub fn turned_size(core: &SessionCore, widget: &forms::Widget) -> Option<(f64, f64)> {
    free_turn(core, widget).map(|t| (t.w, t.h))
}

/// The `/Matrix` a redrawn appearance carries: the quarter turn alone, or
/// the quarter turn plus the widget's free angle. `None` for upright.
#[must_use]
pub fn redraw_matrix(core: &SessionCore, widget: &forms::Widget, quarter: i64) -> Option<[f64; 6]> {
    match free_turn(core, widget) {
        // `quarter` is 0, 90, 180 or 270; the cast is exact.
        #[allow(clippy::cast_precision_loss)]
        Some(t) => Some(rotation_matrix(quarter as f64 + t.degrees)),
        None => crate::dr_fonts::quarter_turn_matrix(quarter),
    }
}

/// A matrix as the six-real array object a `/Matrix` entry holds.
#[must_use]
pub fn matrix_object(m: [f64; 6]) -> pdfcer_model::object::Object {
    pdfcer_model::object::Object::Array(
        m.iter()
            .map(|v| pdfcer_model::object::Object::Real(*v))
            .collect(),
    )
}
