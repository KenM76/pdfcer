//! One-line delegators from [`EditSession`] to the authoring kernel in
//! `pdfcer_forms::verbs::author_kernel`, so the verbs that stay in core
//! (choice authoring, paste, regroup, sign) keep their call sites.

use crate::edit::*;

impl EditSession {
    /// Delegates to the forms-crate body of the same name.
    pub(crate) fn document_is_tagged(&self) -> bool {
        pdfcer_forms::verbs::author_kernel::document_is_tagged(&self.core)
    }

    /// Delegates to the forms-crate body of the same name.
    pub(crate) fn acroform_register_write(
        &self,
        field_id: ObjId,
        dr_fonts: &DrFonts,
    ) -> Result<(ObjectWrite, Vec<ObjectWrite>), EditError> {
        Ok(pdfcer_forms::verbs::author_kernel::acroform_register_write(
            &self.core, field_id, dr_fonts,
        )?)
    }

    /// Delegates to the forms-crate body of the same name.
    pub(crate) fn dr_font_objects(
        &mut self,
        also: &[pdfcer_fonts::fontdata::Std14],
    ) -> Result<DrFonts, EditError> {
        Ok(pdfcer_forms::verbs::author_kernel::dr_font_objects(
            &mut self.core,
            also,
        )?)
    }

    /// Delegates to the forms-crate body of the same name.
    pub(crate) fn planned_dr_font_objects(
        &self,
        also: &[pdfcer_fonts::fontdata::Std14],
    ) -> Result<DrFonts, EditError> {
        Ok(pdfcer_forms::verbs::author_kernel::planned_dr_font_objects(
            &self.core, also,
        )?)
    }
}
