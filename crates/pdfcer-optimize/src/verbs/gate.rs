//! The whole-document refusals an optimize run checks before planning.

use pdfcer_session::session::SessionCore;
use pdfcer_session::signature_status::census;

use crate::{OptimizeError, OptimizeSettings, Refusal};

/// The refusals, or the disclosures for overridden ones.
pub fn optimize_gate(
    core: &SessionCore,
    settings: &OptimizeSettings,
) -> Result<Vec<String>, OptimizeError> {
    let mut refusals = Vec::new();
    let mut notes = Vec::new();
    if core.base.encryption().is_some() {
        refusals.push(Refusal::Encrypted);
    }
    let census = census(core);
    if census.signatures > 0 {
        if settings.allow_signed {
            notes.push(format!(
                "{} signature(s) will be invalidated by the rewrite",
                census.signatures
            ));
        } else {
            refusals.push(Refusal::Signed {
                signatures: census.signatures,
                certifications: census.certifications,
            });
        }
    }
    if refusals.is_empty() {
        Ok(notes)
    } else {
        Err(OptimizeError::Refused(refusals))
    }
}
