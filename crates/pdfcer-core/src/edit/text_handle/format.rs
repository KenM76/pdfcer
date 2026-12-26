//! The decorated one-shot `set_format`.

use crate::edit::*;
use crate::text_edit::{FormatError, FormatOptions, FormatOutcome, FormatRequest};

/// Format the page's own text in place: change the run's size, fill colour,
/// and/or font family — reusing Pass 14.1's advance-preserving surgery — and
/// save incrementally.
///
/// Returns the appended PDF bytes plus a
/// [`FormatReport`](crate::text_edit::FormatReport) carrying every
/// disclosure. A family change whose target cannot cover the run yields
/// [`FormatError::CoverageFailure`] BEFORE any save (nothing partially
/// applied, rule 4).
///
/// # Errors
///
/// See [`FormatError`]: a no-op, an invalid colour, a missing target font, a
/// named coverage/classification refusal, no match, an unsupported run, an
/// encrypted document, a parse/page-tree failure, or a save failure.
pub fn set_format(
    doc: &Document,
    req: &FormatRequest,
    opts: &FormatOptions,
) -> Result<FormatOutcome, FormatError> {
    if req.set_decoration.is_none() {
        return crate::text_edit::set_format_undecorated(doc, req, opts);
    }
    if req.is_empty() {
        return Err(FormatError::NoOp);
    }
    if crate::encryption_gate::forbids(doc, &[pdfcer_model::crypto::PermissionBit::ModifyContents])
    {
        return Err(FormatError::Encrypted);
    }
    set_format_in_session(doc, req, opts)
}

/// [`set_format`] for a decoration request: the rules are drawn by the edit
/// session's post-command refresh, so the one-shot path runs one.
fn set_format_in_session(
    doc: &Document,
    req: &FormatRequest,
    opts: &FormatOptions,
) -> Result<FormatOutcome, FormatError> {
    let copy = Document::from_bytes(doc.bytes().to_vec()).map_err(|e| {
        FormatError::Unsupported(format!(
            "the document could not be reopened for the edit: {e}"
        ))
    })?;
    let mut session = EditSession::new(copy);
    let report = session.text_mut().format_text(req, opts)?;
    let (bytes, _) = session.to_incremental_bytes(&pdfcer_model::writer::SaveOptions::identity())?;
    Ok(FormatOutcome::new(bytes, report))
}
