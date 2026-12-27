//! One-line delegators from [`EditSession`] to the authoring kernel in
//! `pdfcer_forms::verbs::author_kernel`, so the verbs that stay in core
//! (choice authoring, paste, regroup, sign) keep their call sites.

use crate::edit::*;

/// Delegates to the forms-crate body of the same name.
pub(crate) fn document_is_tagged(session: &EditSession) -> bool {
    pdfcer_forms::verbs::author_kernel::document_is_tagged(&session.core)
}

/// Delegates to the forms-crate body of the same name.
pub(crate) fn dr_font_objects(
    session: &mut EditSession,
    also: &[pdfcer_fonts::fontdata::Std14],
) -> Result<DrFonts, EditError> {
    Ok(pdfcer_forms::verbs::author_kernel::dr_font_objects(
        &mut session.core,
        also,
    )?)
}

/// Delegates to the forms-crate body of the same name.
pub(crate) fn planned_dr_font_objects(
    session: &EditSession,
    also: &[pdfcer_fonts::fontdata::Std14],
) -> Result<DrFonts, EditError> {
    Ok(pdfcer_forms::verbs::author_kernel::planned_dr_font_objects(
        &session.core,
        also,
    )?)
}
