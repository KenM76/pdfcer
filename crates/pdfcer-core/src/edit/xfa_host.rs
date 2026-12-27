//! The session's side of [`pdfcer_xfa::verbs`]: the encryption and
//! certification gates and the page count it cannot reach itself.

use super::{EditError, EditSession};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_xfa::verbs::XfaHost;

impl XfaHost for EditSession {
    type Error = EditError;

    fn gate_materialize(&self, remove_signatures: bool) -> Result<usize, EditError> {
        if crate::encryption_gate::forbids(
            &self.core.base,
            &[PermissionBit::Assemble, PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        if remove_signatures {
            Ok(self.signing().signature_census().signatures)
        } else {
            Ok(crate::edit::refusals::check_certification(self)?.signatures)
        }
    }

    fn page_count(&self) -> usize {
        self.revision().page_slots().map_or(0, |s| s.len())
    }
}
