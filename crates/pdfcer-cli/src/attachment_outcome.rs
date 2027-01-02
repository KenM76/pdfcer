//! What an attachment edit disclosed: a file that is still in the document,
//! a file that was replaced.

use std::path::Path;

use pdfcer_attach::verbs::{AttachOutcome, StillInDocument};

/// The summary tokens for a file taken off the attachment list. When it is
/// still in the document, stderr says so, and where.
pub(crate) fn still_in_document(
    input: &Path,
    what: &str,
    still: Option<&StillInDocument>,
) -> String {
    let Some(still) = still else {
        return "still_in_document=0".to_owned();
    };
    eprintln!(
        "pdfcer: {}: {what} is off the attachment list but STILL IN the document: {}. Its \
         data was kept.",
        input.display(),
        places(still)
    );
    format!(
        "still_in_document=1 still_on_pages={} still_listed_as={:?} still_used_elsewhere={}",
        pages(still),
        still.listed_as,
        u32::from(still.elsewhere)
    )
}

/// The summary tokens for an attached file. A replaced file is named on
/// stderr.
pub(crate) fn attached(input: &Path, outcome: &AttachOutcome) -> String {
    let key = String::from_utf8_lossy(&outcome.tree_key);
    let Some(replaced) = &outcome.replaced else {
        return format!("key={key:?} replaced=0");
    };
    eprintln!(
        "pdfcer: {}: REPLACED the attachment {:?} the document already listed.",
        input.display(),
        replaced.name
    );
    let still = outcome.replaced_still_in_document.as_ref();
    format!(
        "key={key:?} replaced=1 {}",
        still_in_document(input, &format!("the replaced {:?}", replaced.name), still)
    )
}

/// One-based page numbers, comma separated; `-` for none.
fn pages(still: &StillInDocument) -> String {
    if still.pages.is_empty() {
        return "-".to_owned();
    }
    let numbers: Vec<String> = still.pages.iter().map(|p| (p + 1).to_string()).collect();
    numbers.join(",")
}

/// The places, as a clause.
fn places(still: &StillInDocument) -> String {
    let mut places = Vec::new();
    if !still.pages.is_empty() {
        places.push(format!("attached to page {}", pages(still)));
    }
    if !still.listed_as.is_empty() {
        places.push(format!("listed as {:?}", still.listed_as));
    }
    if still.elsewhere {
        places.push("something else in it uses the file".to_owned());
    }
    places.join("; ")
}
