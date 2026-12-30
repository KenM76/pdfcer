//! Annotation verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::AnnotationsMut` is the public
//! surface, and each of its methods here is a one-line delegator mapping
//! `AnnotEditError` onto `pdfcer_core::edit::EditError` variant for variant.
//! A verb takes any [`SessionHost`](pdfcer_session::apply::SessionHost), so
//! the wrapper's commit hooks run exactly as when the body lived in core.

mod annots;
pub mod ap_opacity;
mod delete;
mod flags;
pub mod geometry;
mod group;
pub mod outline;
mod reorder;
mod transform;

pub use annots::{annots_append, remove_from_annots};
pub use delete::{
    AnnotDeletionPlan, appearance_streams_owned_by, delete_annotation_general,
    plan_annotation_deletion, preview_annotation_deletion,
};
pub use flags::{set_annotation_flags, set_annotation_layer, set_annotation_open};
pub use group::{
    AnnotationGroupChange, AnnotationGroupError, GroupEditError, GroupNesting, IsDimension,
    group_annotations, merge_annotation_groups, ungroup_annotations,
};
pub use reorder::{annots_array_is_shared, reorder_annotations};
pub use transform::{move_annotation, rotate_annotation, set_annotation_rotation};

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot, PageTreeError};
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

use crate::annot::{Annotation, page_annotations};

/// A refusal from a verb in this module, one variant per
/// `pdfcer_core::edit::EditError` variant of the same name and shape; the
/// meaning and the operator-facing message live on that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum AnnotEditError {
    DocumentEncrypted,
    ObjectNumbersExhausted,
    PageTree(PageTreeError),
    PageOutOfRange {
        index: usize,
        count: usize,
    },
    NotADictionary {
        id: ObjId,
        key: &'static str,
    },
    CertificationForbidsChange {
        permission: u8,
    },
    ObjectCreationWouldExposeHiddenObjects {
        count: usize,
    },
    AnnotationNotFound {
        id: ObjId,
    },
    AnnotationLocked {
        id: ObjId,
        subtype: String,
    },
    AnnotationMoveWrongVerb {
        subtype: String,
        use_instead: &'static str,
        why: &'static str,
    },
    AnnotationRectMissing {
        subtype: String,
    },
    AnnotationRotationUnreadable {
        subtype: String,
        why: &'static str,
    },
    ResizeFactorInvalid {
        axis: &'static str,
        value: f64,
    },
    LayerNotFound {
        id: ObjId,
    },
    ObjectInPageTree {
        name: String,
        object: u32,
    },
    AnnotsNotAnArray {
        page: ObjId,
    },
    AnnotsDuplicateReference {
        page_index: usize,
        id: ObjId,
    },
    TrapNetMustStayLast {
        page_index: usize,
        id: ObjId,
    },
    AnnotsNotAPermutation {
        page_index: usize,
        expected: usize,
        listed: usize,
        missing: Vec<ObjId>,
        unknown: Vec<ObjId>,
        repeated: Vec<ObjId>,
    },
    AnnotStatesMismatch {
        page_index: usize,
        expected: usize,
        got: usize,
    },
    AppearanceHasStates {
        id: ObjId,
    },
    AnnotationNotFlattenable {
        id: ObjId,
        reason: crate::flatten_refusal::AnnotFlattenRefusalReason,
    },
}

impl From<PageTreeError> for AnnotEditError {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

/// Find an annotation by object id, and hand back the whole document's
/// annotations alongside it, from one walk so the two cannot disagree.
///
/// # Errors
///
/// [`AnnotEditError::AnnotationNotFound`] when no page's `/Annots` lists the
/// id; [`AnnotEditError::PageTree`] when the page tree cannot be walked.
pub fn locate_annotation(
    core: &SessionCore,
    annot_id: ObjId,
) -> Result<(Annotation, Vec<Annotation>), AnnotEditError> {
    let slots = page_tree::page_slots(core)?;
    let mut found = None;
    let mut all: Vec<Annotation> = Vec::new();
    for slot in &slots {
        for annot in page_annotations(core, slot.id) {
            if annot.id == Some(annot_id) {
                found = Some(annot.clone());
            }
            all.push(annot);
        }
    }
    found
        .map(|target| (target, all))
        .ok_or(AnnotEditError::AnnotationNotFound { id: annot_id })
}

/// The object id of `annot`'s `/AP` `/N`, when it is a direct reference.
pub fn existing_appearance_id(annot: &Dict) -> Option<ObjId> {
    match annot.get(b"AP") {
        Some(Object::Dict(ap)) => ap.get(b"N").and_then(Object::as_reference),
        _ => None,
    }
}

/// Refuse when a certification signature's `/P` forbids a structural change
/// (ISO 32000-1 §12.8.2.2).
fn check_certification(core: &SessionCore) -> Result<(), AnnotEditError> {
    match census(core).structural_refusal() {
        Some(permission) => Err(AnnotEditError::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// The certification gate for annotation changes: permissive at `/P 3`
/// (§12.8.2.2 Table 254).
pub fn check_certification_for_annotation(core: &SessionCore) -> Result<(), AnnotEditError> {
    match census(core).annotation_refusal() {
        Some(permission) => Err(AnnotEditError::CertificationForbidsChange { permission }),
        None => Ok(()),
    }
}

/// The guards every annotation-authoring verb applies, in order (encryption,
/// certification, page, hidden objects), returning the page slots and the
/// target page's id.
///
/// # Errors
///
/// [`AnnotEditError::DocumentEncrypted`] when the Annotate permission is
/// withheld, [`AnnotEditError::CertificationForbidsChange`],
/// [`AnnotEditError::PageTree`], [`AnnotEditError::PageOutOfRange`], and
/// [`AnnotEditError::ObjectCreationWouldExposeHiddenObjects`] when the file's
/// `/Size` suppresses objects a new one would expose.
pub fn annotation_author_target(
    core: &SessionCore,
    page_index: usize,
) -> Result<(Vec<PageSlot>, ObjId), AnnotEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    check_certification_for_annotation(core)?;
    let slots = page_tree::page_slots(core)?;
    let count = slots.len();
    let page_id = slots
        .get(page_index)
        .ok_or(AnnotEditError::PageOutOfRange {
            index: page_index,
            count,
        })?
        .id;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(AnnotEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    Ok((slots, page_id))
}

/// Whether `layer` is a dictionary listed in `/OCProperties /OCGs`
/// (ISO 32000-1 §8.11.4.2).
pub fn is_registered_layer(core: &SessionCore, layer: ObjId) -> bool {
    let properties = core
        .catalog_id()
        .and_then(|c| core.value(c))
        .and_then(Object::as_dict)
        .and_then(|c| core.deref_dict(c.get(b"OCProperties")));
    let ocgs = properties.as_ref().and_then(|o| core.deref(o.get(b"OCGs")));
    let registered = ocgs
        .and_then(Object::as_array)
        .is_some_and(|a| a.iter().any(|o| o.as_reference() == Some(layer)));
    registered && matches!(core.value(layer), Some(Object::Dict(_)))
}
