//! The core-only facts the signature verb bodies in `pdfcer_sign::verbs` need.

use crate::edit::{EditSession, ImportedImage, ObjId, ObjectWrite, SaveOptions, SaveReport};
use pdfcer_model::writer::WriteError;
use pdfcer_sign::sign::apply::SignApplyError;
use pdfcer_sign::verbs::SignHost;

impl SignHost for EditSession {
    fn redaction_pending(&self) -> bool {
        self.redaction_pending
    }

    fn stage_image_xobject(
        &mut self,
        img: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<ObjId, SignApplyError> {
        let (id, _) = crate::edit::authoring::stage_image_xobject(self, img, objects)?;
        Ok(id)
    }

    fn register_field(
        &mut self,
        field_id: ObjId,
    ) -> Result<(ObjectWrite, Vec<ObjectWrite>), SignApplyError> {
        let dr_fonts = crate::edit::form_handle::kernel::dr_font_objects(self, &[])?;
        Ok(pdfcer_forms::verbs::author_kernel::acroform_register_write(
            &self.core, field_id, &dr_fonts,
        )
        .map_err(crate::edit::EditError::from)?)
    }

    fn to_incremental_bytes(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), WriteError> {
        EditSession::to_incremental_bytes(self, options)
    }
}

impl pdfcer_sign::verbs::signing_handle::SigningHost for EditSession {
    type Error = crate::edit::EditError;

    fn apply_error(e: pdfcer_sign::verbs::SignVerbError) -> SignApplyError {
        pdfcer_edit_error::apply_error(e)
    }
}
