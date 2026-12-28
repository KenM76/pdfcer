//! The annotation step of [`PdfaMut::convert_to_pdfa`](crate::edit::PdfaMut::convert_to_pdfa): annotation
//! flags and the shape of the appearance dictionary (spec RAG
//! `pdfa__req__interactive.md` rows IA-1 to IA-10).
//!
//! A changed `/AP` is written as a direct dictionary on the annotation, so
//! an appearance dictionary shared with another annotation is never edited.

use super::{EditError, EditSession};
use crate::preflight::{PdfaConversionReport, PdfaLevel};
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_preflight::verbs::Claims;
use pdfcer_preflight::verbs::pdfa_claim::Log;

/// Make every page annotation's `/F` and `/AP` conform to `level`, as
/// one commit, and report it (rule 4: annotations made visible and
/// appearance states removed are disclosed).
pub(super) fn settle_pdfa_annotations(
    session: &mut EditSession,
    level: PdfaLevel,
    report: &mut PdfaConversionReport,
) -> Result<(), EditError> {
    let pages: Vec<ObjId> = session.pages()?.iter().map(|p| p.id).collect();
    let mut log = Log {
        steps: &mut report.steps,
        disclosures: &mut report.disclosures,
    };
    Ok(Claims::new(session).settle_pdfa_annotations(level, &pages, &mut log)?)
}

/// The page's `/Annots` entries, through one reference.
pub(super) fn page_annots(session: &EditSession, page: ObjId) -> Vec<Object> {
    let annots = session
        .value(page)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"Annots"));
    match annots.and_then(|o| deref(session, o)) {
        Some(Object::Array(items)) => items.clone(),
        _ => Vec::new(),
    }
}

/// The name at `key`, following one reference.
pub(super) fn name_of(session: &EditSession, d: &Dict, key: &[u8]) -> Option<Vec<u8>> {
    pdfcer_preflight::verbs::pdfa_annots::name_of(&session.core, d, key)
}

/// `value`, following one reference.
pub(super) fn deref<'v>(session: &'v EditSession, value: &'v Object) -> Option<&'v Object> {
    session.core.deref(Some(value))
}
