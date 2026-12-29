//! The row and summary formatting of `list-attachments`.

use pdfcer_attach::{Attachment, AttachmentNotes};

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
