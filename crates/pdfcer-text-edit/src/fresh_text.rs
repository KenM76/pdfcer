//! Request checks shared by the verbs that lay out fresh text (add-text,
//! place-text): the leading, and what a point-anchored add does not apply.

use super::addtext::{AddTextError, AddTextRequest};
use super::placetext::{PageTemplate, PlaceTextError};
use super::reflow::BlockAlignment;

/// Leading as a multiple of the font size when the operator gives none.
/// Fresh text has no baselines to measure, so the value is derived and
/// disclosed as such.
pub(crate) const DEFAULT_LEADING_FRAC: f64 = 1.2;

/// The leading to lay out with and whether it was derived: `requested`, else
/// `1.2 x size`. `Err(requested)` when it is not positive and finite: an
/// unusable value is refused, never replaced.
pub(crate) fn resolve_leading(requested: Option<f64>, size: f64) -> Result<(f64, bool), f64> {
    match requested {
        Some(l) if l.is_finite() && l > 0.0 => Ok((l, false)),
        Some(l) => Err(l),
        None => Ok((DEFAULT_LEADING_FRAC * size, true)),
    }
}

impl PageTemplate {
    /// The leading actually used, and whether it was derived rather than given.
    pub(crate) fn resolved_leading(&self) -> Result<(f64, bool), PlaceTextError> {
        resolve_leading(self.leading, self.size).map_err(PlaceTextError::InvalidLeading)
    }
}

/// The request-only refusals of an add, in either placement mode.
pub(crate) fn check_add_request(req: &AddTextRequest) -> Result<(), AddTextError> {
    if req.text.is_empty() {
        return Err(AddTextError::EmptyText);
    }
    if !req.size.is_finite() || req.size <= 0.0 {
        return Err(AddTextError::InvalidSize(req.size));
    }
    if let Some(a) = req.fill_alpha.filter(|a| !(0.0..=1.0).contains(a)) {
        return Err(AddTextError::InvalidOpacity(a));
    }
    resolve_leading(req.leading, req.size)
        .map(|_| ())
        .map_err(AddTextError::InvalidLeading)
}

/// What a point-anchored add was asked for and did not apply: it is one line
/// starting at the anchor, so a leading has no second baseline to space and
/// an alignment has no width to align within.
pub(crate) fn point_unapplied(req: &AddTextRequest) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(l) = req.leading {
        notes.push(format!(
            "add-text: the requested leading {l:.2}pt was NOT applied: text anchored at a point \
             is a single line; give a box to lay out more than one"
        ));
    }
    if req.alignment != BlockAlignment::Left {
        notes.push(format!(
            "add-text: the requested alignment {} was NOT applied: text anchored at a point \
             starts at the anchor; give a box to align within",
            req.alignment.as_str()
        ));
    }
    notes
}
