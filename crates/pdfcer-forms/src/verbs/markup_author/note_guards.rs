//! The refusals a note edit applies before touching the annotation.

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation, locate_annotation};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::ObjId;
use pdfcer_session::session::encryption_forbids;

use super::{MarkupAuthorFault, MarkupAuthorHost};

/// Locate `annot_id` and refuse every edit its note may not take, in this
/// order: not found, encrypted, a ce dimension (its text is its measurement),
/// a form widget (its `/Contents` is the field's tooltip), locked contents,
/// certification. Returns the annotation as listed.
pub(super) fn guard_note_edit<H: MarkupAuthorHost + ?Sized>(
    host: &H,
    annot_id: ObjId,
) -> Result<Annotation, MarkupAuthorFault> {
    let core = host.core();
    let (target, _all) = locate_annotation(core, annot_id)?;
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    if host.belongs_to_dimension_verb(annot_id, &target) {
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "ce dimension".to_owned(),
            use_instead: "set_dimension_label",
            why: "a ce dimension's text IS its measurement, so writing it must go through the verb that keeps the two agreeing -- an override there SHADOWS the measured value rather than replacing it, and clearing the override restores the measurement exactly",
        }
        .into());
    }
    if target.subtype == b"Widget" {
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "form widget".to_owned(),
            use_instead: "edit_field(fqn, &FieldEdit::new().with_tooltip(..))",
            why: "a widget's /Contents is its field's tooltip (§12.5.6.19), which belongs to the FIELD and may be shared by several widgets",
        }
        .into());
    }
    if target.flags.locked_contents() {
        return Err(MarkupAuthorFault::AnnotationContentsLocked {
            id: annot_id,
            subtype: target.subtype_label(),
        });
    }
    check_certification_for_annotation(core)?;
    Ok(target)
}
