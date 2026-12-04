//! Annotations on the pages that read as ce dimensions without a sidecar
//! record: another writer's angles, radii, diameters, centre lines and marks
//! ([`crate::dimension::annot_form`]).

use super::EditSession;
use crate::dimension::DimensionModel;
use crate::object::{Dict, Object};

/// `model` plus a record for every such unrecorded annotation on any page.
pub(super) fn with_sidecarless_forms(
    s: &EditSession,
    model: Option<DimensionModel>,
) -> Option<DimensionModel> {
    let graph = s.graph();
    let annots: Vec<_> = (s.page_slots().unwrap_or_default().iter())
        .flat_map(|slot| crate::annot::page_annotations(&graph, slot.id))
        .filter_map(|a| a.id)
        .collect();
    crate::dimension::reconcile::adopt_sidecarless_forms(model, annots, |id| s.value(id).cloned())
}

/// Whether `annot` is in the angle form or a centre form, its names resolved
/// through `s`.
pub(super) fn is_measure_kind_form(s: &EditSession, annot: &Dict) -> bool {
    crate::dimension::annot_form::is_measure_kind_form(annot, |o| match o {
        Object::Reference(r) => s.value(*r).cloned().unwrap_or(Object::Null),
        other => other.clone(),
    })
}
