//! Pieces of the one ce-dimension regeneration path
//! (`EditSession::regenerate_dimension_writes`).

use super::{EditError, EditSession};
use crate::dimension::{
    AUTHORED_ANNOT_KEYS, AUTHORED_MEASURE_KEY, DimensionId, DimensionModel, FractionMode,
};
use crate::object::{Dict, Name, ObjId, Object};

/// Refuse the whole regeneration when any wired member's annotation has
/// the Locked flag (ISO 32000-1 12.5.3 Table 165 bit 8: the annotation
/// may not be modified). Checked for every member before any write is
/// built, so a group-wide change is never half-applied; the error names
/// the locked annotation's object.
pub(super) fn refuse_locked_dimensions(
    session: &EditSession,
    model: &DimensionModel,
    ids: &[DimensionId],
) -> Result<(), EditError> {
    ids.iter()
        .filter_map(|&id| model.dimension(id))
        .filter(|r| r.ap.is_some())
        .try_for_each(|r| session.refuse_locked_dimension(r.annot))
}

/// The annotation dictionary after regeneration: the EXISTING one, so
/// `/P`, `/OC`, `/F` and any foreign key survive, with only the keys
/// authoring owns overwritten. A key authoring did not produce for the
/// new state (an uncalibrated group has no `/Measure`) is removed rather
/// than left claiming a scale that no longer applies.
pub(super) fn reauthored_annot(session: &EditSession, annot_id: ObjId, authored: &Dict) -> Dict {
    let mut annot = session
        .value(annot_id)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    for key in AUTHORED_ANNOT_KEYS
        .into_iter()
        .chain(std::iter::once(AUTHORED_MEASURE_KEY))
    {
        match authored.get(key) {
            Some(v) => {
                annot.insert(Name::from(key), v.clone());
            }
            None => {
                annot.remove(key);
            }
        }
    }
    annot
}

/// Refuse a number format the sidecar could not read back.
pub(super) fn check_storable(fraction: Option<FractionMode>) -> Result<(), EditError> {
    match fraction {
        Some(f) if !f.is_storable() => Err(EditError::DimensionFormatOutOfRange { fraction: f }),
        _ => Ok(()),
    }
}
