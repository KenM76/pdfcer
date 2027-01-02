//! Row formatting for `list-attachments`, and the cut half of `extract-attachment`.

use std::path::Path;

use pdfcer_attach::verbs::AttachmentKeyRefusal;
use pdfcer_attach::{Attachment, AttachmentKind, AttachmentNotes};

use crate::arg_types::{ProducerArg, SaveMode};
use crate::edit_common::{finish_edit, open_for_edit, report_edit_error, save_edited};

/// Print one `attachment …` row; a locked one ends in ` LOCKED`.
pub(crate) fn print_attachment_row(a: &Attachment) {
    // The RAW name, deliberately — it is what the document says, and
    // an operator investigating a suspicious file needs pdfcer's
    // evidence rather than pdfcer's cleanup. `safe_name()` exists for
    // the moment bytes are written somewhere, which this command
    // never does.
    let safe = a.safe_name();
    let changed = if safe.changed {
        format!(
            " UNSAFE_NAME safe={:?} hazards={:?}",
            safe.value, safe.hazards
        )
    } else {
        String::new()
    };
    // A COMPACT kind, not the derived Debug. The real one prints
    // `tree_key: [254, 255, 0, 115, ...]` — UTF-16BE bytes where a
    // reader expects a name, plus object ids nobody asked for. The
    // page number is the part that matters for a page-level
    // attachment; the tree key IS the name, already printed.
    let kind = match &a.kind {
        pdfcer_attach::AttachmentKind::DocumentLevel { .. } => "document".to_owned(),
        pdfcer_attach::AttachmentKind::PageAnnotation { page_index, .. } => {
            format!("page:{}", page_index + 1)
        }
        // `AttachmentKind` is `#[non_exhaustive]`, so a kind added
        // later lands here. Reported as unknown rather than folded
        // into "document" — a wrong label is worse than an honest
        // gap, because only one of the two prompts anyone to look.
        _ => "unknown".to_owned(),
    };
    let locked = if a.locked { " LOCKED" } else { "" };
    println!(
        "attachment name={:?} kind={kind} desc={:?} source={:?} mime={} modified={}{changed}{locked}",
        a.name,
        a.description.as_deref().unwrap_or("-"),
        a.name_source,
        a.mime.as_deref().unwrap_or("-"),
        a.modified.as_deref().unwrap_or("-"),
    );
}

/// The summary's warning tokens, or `clean`.
pub(crate) fn attachment_warnings(notes: &AttachmentNotes, locked: usize) -> String {
    // Same reasoning as the outline diagnostics: only what is not clean.
    let mut n: Vec<String> = Vec::new();
    if notes.page_tree_unwalkable {
        n.push("page_tree_unwalkable".to_owned());
    }
    if notes.truncated {
        n.push("truncated".to_owned());
    }
    if notes.name_tree_budget_exhausted {
        n.push("name_tree_budget_exhausted".to_owned());
    }
    for (c, name) in [
        (notes.name_tree_cycles, "name_tree_cycles"),
        (notes.malformed_tree_entries, "malformed_tree_entries"),
        (
            notes.annotations_without_filespec,
            "annotations_without_filespec",
        ),
        (notes.filespecs_without_stream, "filespecs_without_stream"),
        (notes.unresolvable_streams, "unresolvable_streams"),
    ] {
        if c > 0 {
            n.push(format!("{name}={c}"));
        }
    }
    if notes.may_be_encrypted {
        n.push("MAY_BE_ENCRYPTED".to_owned());
    }
    if locked > 0 {
        n.push(format!("locked={locked}"));
    }
    if n.is_empty() {
        "clean".to_owned()
    } else {
        n.join(" ")
    }
}

/// The name-tree key `extract-attachment --cut` removes `found` by.
///
/// Checked before anything is written, so a cut that cannot happen extracts
/// nothing either. `Err` is the exit code, the reason already on stderr.
pub(crate) fn cut_key(
    input: &Path,
    items: &[Attachment],
    found: &Attachment,
) -> Result<Vec<u8>, u8> {
    let AttachmentKind::DocumentLevel { tree_key } = &found.kind else {
        eprintln!(
            "pdfcer: {}: {:?} lives on a page as an annotation, not in the document's \
             embedded-file list, so --cut cannot remove it; nothing was extracted. Extract it \
             without --cut, and remove it as an annotation.",
            input.display(),
            found.name
        );
        return Err(crate::exit::EDIT_REFUSED);
    };
    let same_key = |a: &&Attachment| matches!(&a.kind, AttachmentKind::DocumentLevel { tree_key: other } if other == tree_key);
    if items.iter().filter(same_key).count() > 1 {
        eprintln!(
            "pdfcer: {}: {:?}: {}",
            input.display(),
            found.name,
            AttachmentKeyRefusal::SharedTreeKey
        );
        return Err(crate::exit::EDIT_REFUSED);
    }
    Ok(tree_key.clone())
}

/// The cut half of `extract-attachment --cut`: remove the entry filed under
/// `key` through the engine's cut verb and save the result to `cut_output`.
pub(crate) fn cut_out(input: &Path, cut_output: &Path, key: &[u8], mode: SaveMode) -> u8 {
    let (source, mut session) = match open_for_edit(input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };
    let still = match session.attachments_mut().cut_attachment_reporting(key) {
        Ok(cut) => crate::attachment_outcome::still_in_document(
            input,
            &format!("{:?}", cut.clip.name),
            cut.still_in_document.as_ref(),
        ),
        Err(err) => return report_edit_error(input, &err),
    };
    let outcome = match save_edited(
        &mut session,
        &source,
        cut_output,
        mode,
        ProducerArg::Preserve,
        false,
    ) {
        Ok(outcome) => outcome,
        Err(code) => return code,
    };
    println!(
        "  cut=1 cut_out={} mode={} changed={} {still}",
        cut_output.display(),
        mode.name(),
        outcome.changed,
    );
    finish_edit(input, &outcome)
}
