//! The core-only facts the signature verb bodies in `pdfcer_sign::verbs` need.

use crate::edit::{EditSession, ImportedImage, ObjId, ObjectWrite, SaveOptions, SaveReport};
use crate::sign::apply::SignApplyError;
use crate::writer::WriteError;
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
        let (id, _) = EditSession::stage_image_xobject(self, img, objects)?;
        Ok(id)
    }

    fn register_field(
        &mut self,
        field_id: ObjId,
    ) -> Result<(ObjectWrite, Vec<ObjectWrite>), SignApplyError> {
        let dr_fonts = self.dr_font_objects(&[])?;
        Ok(self.acroform_register_write(field_id, &dr_fonts)?)
    }

    fn to_incremental_bytes(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), WriteError> {
        EditSession::to_incremental_bytes(self, options)
    }
}
