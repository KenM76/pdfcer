//! The session's side of [`pdfcer_xfa::verbs`]: the encryption and
//! certification gates and the page count it cannot reach itself.

use super::{EditError, EditSession};
use crate::crypto::PermissionBit;
use pdfcer_xfa::verbs::{XfaFault, XfaHost};

impl From<XfaFault> for EditError {
    fn from(fault: XfaFault) -> Self {
        match fault {
            XfaFault::NotDynamic => EditError::XfaNotDynamic,
            XfaFault::Signed { signatures } => EditError::XfaSigned { signatures },
            XfaFault::NotADictionary { id, key } => EditError::NotADictionary { id, key },
            XfaFault::ObjectNumbersExhausted => EditError::ObjectNumbersExhausted,
        }
    }
}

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
            Ok(self.check_certification()?.signatures)
        }
    }

    fn page_count(&self) -> usize {
        self.page_slots().map_or(0, |s| s.len())
    }
}
