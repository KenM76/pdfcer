//! Annotation verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::AnnotationsMut` is the public
//! surface, and each of its methods here is a one-line delegator mapping
//! `AnnotEditError` onto `pdfcer_core::edit::EditError` variant for variant.
//! A verb takes any [`SessionHost`](pdfcer_session::apply::SessionHost), so
//! the wrapper's commit hooks run exactly as when the body lived in core.

mod flags;
pub mod geometry;
mod reorder;
mod transform;

pub use flags::{set_annotation_flags, set_annotation_layer, set_annotation_open};
pub use reorder::{annots_array_is_shared, reorder_annotations};
pub use transform::{move_annotation, rotate_annotation, set_annotation_rotation};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::{self, PageTreeError};
use pdfcer_session::session::SessionCore;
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
/// (ISO 32000-1 §12.8.2.2); the twin of core's `check_certification`.
fn check_certification(core: &SessionCore) -> Result<(), AnnotEditError> {
    let found = census(core);
    if found.forbids_structural_change() {
        return Err(AnnotEditError::CertificationForbidsChange {
            permission: found.certification_permission.unwrap_or(2),
        });
    }
    Ok(())
}

/// The certification gate for annotation changes: permissive at `/P 3`
/// (§12.8.2.2 Table 254, "annotation creation, deletion, and
/// modification"), with `/P` defaulting to 2. The twin of core's
/// `check_certification_for_annotation`.
fn check_certification_for_annotation(core: &SessionCore) -> Result<(), AnnotEditError> {
    let found = census(core);
    if found.forbids_structural_change() {
        let permission = found.certification_permission.unwrap_or(2);
        if permission < 3 {
            return Err(AnnotEditError::CertificationForbidsChange { permission });
        }
    }
    Ok(())
}

/// Whether `layer` is a dictionary listed in `/OCProperties /OCGs`
/// (ISO 32000-1 §8.11.4.2).
pub fn is_registered_layer(core: &SessionCore, layer: ObjId) -> bool {
    let ocgs = core
        .catalog_id()
        .and_then(|c| core.value(c))
        .and_then(Object::as_dict)
        .and_then(|c| deref_once(core, c.get(b"OCProperties")))
        .and_then(|o| match o {
            Object::Dict(d) => Some(d),
            Object::Stream(s) => Some(&s.dict),
            _ => None,
        })
        .and_then(|o| deref_once(core, o.get(b"OCGs")));
    let registered = ocgs
        .and_then(Object::as_array)
        .is_some_and(|a| a.iter().any(|o| o.as_reference() == Some(layer)));
    registered && matches!(core.value(layer), Some(Object::Dict(_)))
}

/// Follow at most one reference, as core's `deref_value` does.
fn deref_once<'a>(core: &'a SessionCore, obj: Option<&'a Object>) -> Option<&'a Object> {
    match obj? {
        Object::Reference(r) => core.value(*r),
        other => Some(other),
    }
}
