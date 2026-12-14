//! The refusals every fill, choice, reset and import shares (§12.5.2 / Table 22).

use pdfcer_model::crypto::PermissionBit;
use pdfcer_session::session::{SessionCore, encryption_forbids};
use pdfcer_session::signature_status::census;

use super::FormEditError;

/// Refuses a fill when an enforced certification signature permits no changes
/// (DocMDP `/P` 1) or a signature field-locks the form (FieldMDP).
pub fn check_certification_for_fill(core: &SessionCore) -> Result<(), FormEditError> {
    let found = census(core);
    if found.perms_enforced && found.signatures > 0 && found.certification_permission == Some(1) {
        return Err(FormEditError::CertificationForbidsChange { permission: 1 });
    }
    if found.field_mdp > 0 {
        return Err(FormEditError::FieldLockedBySignature);
    }
    Ok(())
}

/// The shared preamble for every fill: the encryption guard, the
/// `/P`-aware fill certification gate, and the `/Size`-suppression guard
/// (a fill creates appearance-stream objects for text/choice fields).
pub fn fill_guards(core: &SessionCore) -> Result<(), FormEditError> {
    if encryption_forbids(
        &core.base,
        &[PermissionBit::FillForms, PermissionBit::Annotate],
    ) {
        return Err(FormEditError::DocumentEncrypted);
    }
    check_certification_for_fill(core)?;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(FormEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    Ok(())
}
