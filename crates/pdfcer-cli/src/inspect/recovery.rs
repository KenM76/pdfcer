//! The `inspect` disclosure of an open that rebuilt the cross-reference
//! table by scan.

use super::*;

/// The recovery-disclosure notes for repaired objects and for candidates
/// the work limit left unexamined; each prints only when its count is not 0.
fn disclose_repairs(file: &Path, report: &pdfcer_model::recover::RecoveryReport) {
    if report.stream_lengths_recovered > 0 {
        eprintln!(
            "pdfcer: {}: NOTE: {} stream(s) had a /Length that did not agree with their \
             endstream keyword; their byte extents were re-derived from the keyword \
             (ISO 32000-1 \u{a7}7.3.8.2 defines /Length in terms of endstream). Those extents \
             are pdfcer's reading of the file, not the file's own claim.",
            file.display(),
            report.stream_lengths_recovered
        );
    }
    if report.missing_endobj_recovered > 0 {
        eprintln!(
            "pdfcer: {}: NOTE: {} object definition(s) had no `endobj` keyword \
             (ISO 32000-1 \u{a7}7.3.10 requires one); each was bounded at the next object \
             header instead of being dropped. Dropping is what pdfcer did before \
             2026-08-07, and when the dropped object was the page tree the saved file \
             named a /Pages object that was not in it.",
            file.display(),
            report.missing_endobj_recovered
        );
    }
    if report.candidates_unexamined > 0 {
        eprintln!(
            "pdfcer: {}: NOTE: recovery stopped after parsing more than the file's size \
             justifies; {} scanned object header(s) later in the file were never examined, \
             so any objects they define (including newer revisions) are absent.",
            file.display(),
            report.candidates_unexamined
        );
    }
    if report.objstm_encrypted_skipped > 0 {
        eprintln!(
            "pdfcer: {}: NOTE: the file is encrypted, so the {} object stream(s) found were \
             not searched: their contents are ciphertext (ISO 32000-1 \u{a7}7.6.1) and a scan \
             cannot list what they hold. Objects stored only in them are absent.",
            file.display(),
            report.objstm_encrypted_skipped
        );
    }
}

/// Print the honest cross-reference-recovery disclosure (decision 013,
/// R20). One counted diagnostic line to stderr plus a save-behaviour note.
///
/// Diagnostics go to **stderr** so a script reading `inspect`'s stdout for
/// the stable `path: PDF version` line is not disturbed; the distinct
/// [`exit::OPENED_VIA_RECOVERY`] status is the machine-readable signal.
pub(crate) fn disclose_recovery(file: &Path, report: &pdfcer_model::recover::RecoveryReport) {
    eprintln!(
        "pdfcer: {}: opened via cross-reference recovery (rebuild-by-scan): \
         reason={:?}, file-level-objects={}, from-object-streams={}, \
         last-wins-collisions={}, trailer={:?}, offset-start={}, \
         stream-lengths-recovered={}, missing-endobj-recovered={}",
        file.display(),
        report.reason,
        report.file_level_objects,
        report.objstm_objects,
        report.last_wins_collisions,
        report.trailer_source,
        report.offset_start,
        report.stream_lengths_recovered,
        report.missing_endobj_recovered,
    );
    eprintln!(
        "pdfcer: {}: NOTE: the cross-reference table was rebuilt in memory; \
         saving will rewrite (normalize) the file, and incremental save is refused.",
        file.display()
    );
    disclose_repairs(file, report);
    // THE LOSS ITSELF, NAMED (owed item 33; the disclosure `Pass 302.0`
    // recorded and nothing printed).
    //
    // `Pass 302.0` gave `RecoveryReport` an `objects_dropped` list so recovery
    // would stop returning a shorter document with no explanation. It wired
    // nothing to it: from a terminal the document was still silently shorter,
    // which is the half of rule 4 that actually bites. This function prints
    // every other field on that struct, and the struct's own doc comment says
    // the CLI surfaces all of them and that "none is rounded away" -- a
    // sentence that was false for exactly one field, the newest.
    //
    // The two reasons are printed SEPARATELY rather than summed, because
    // they are different news. `IdMismatch` means a definition contradicted
    // the offset that found it -- always worth a human's attention. `Unparseable`
    // is overwhelmingly binary data inside a stream that happens to spell
    // `N G obj`, and is routine; a combined count would make every ordinary
    // recovery look as alarming as a real loss, which is how a disclosure
    // trains its reader to ignore it.
    if !report.objects_dropped.is_empty() {
        use pdfcer_model::recover::DropReason;
        let mut unparseable: Vec<u32> = Vec::new();
        let mut mismatched: Vec<u32> = Vec::new();
        for d in &report.objects_dropped {
            match d.reason {
                DropReason::IdMismatch => mismatched.push(d.number),
                // `_` rather than naming `Unparseable`: `DropReason` is
                // `#[non_exhaustive]`, and a future reason must land in the
                // conservative bucket rather than stop this compiling or,
                // worse, go unreported.
                _ => unparseable.push(d.number),
            }
        }
        let list = |v: &[u32]| v.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        if !mismatched.is_empty() {
            eprintln!(
                "pdfcer: {}: NOTE: {} scanned object(s) were NOT kept because the \
                 definition's own object number disagreed with the header that found \
                 it: {}. A definition that contradicts its offset cannot be trusted to \
                 be what the offset claimed, so it is dropped rather than guessed at.",
                file.display(),
                mismatched.len(),
                list(&mismatched),
            );
        }
        if !unparseable.is_empty() {
            eprintln!(
                "pdfcer: {}: NOTE: {} scanned object header(s) did not parse and were \
                 NOT kept: {}. Most are binary data inside a stream that happens to \
                 spell `N G obj` and cost nothing; a genuinely corrupt object looks the \
                 same from here, so if a page is blank or missing, these numbers are \
                 where it went.",
                file.display(),
                unparseable.len(),
                list(&unparseable),
            );
        }
    }
}
