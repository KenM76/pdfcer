//! The stderr disclosure for a document opened without its key.

use pdfcer_model::document::Document;

/// The one-line note for a keyless open, or `None` for every other open.
///
/// ISO 32000-1 §7.6.5 lets a document encrypt only its embedded files; pdfcer
/// then opens it without a password and keeps those locked. The note says so,
/// and how many, so a reader of the output never mistakes a locked attachment
/// for a missing one.
pub(crate) fn note(doc: &Document) -> Option<String> {
    let enc = doc.encryption().filter(|e| !e.has_key())?;
    let locked = enc.locked_streams().len();
    Some(format!(
        "note: opened without its password: the pages are not encrypted, but {locked} embedded \
         file stream(s) stay encrypted and cannot be read or extracted, and the document cannot \
         be saved; pass --open-password or --open-password-file to unlock it"
    ))
}

/// Print [`note`] to stderr.
pub(crate) fn disclose(doc: &Document) {
    if let Some(line) = note(doc) {
        eprintln!("pdfcer: {line}");
    }
}
