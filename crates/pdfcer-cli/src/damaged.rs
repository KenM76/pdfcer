//! The page list for commands that only render or export pixels: a damaged
//! page-tree kid is skipped and said, never fatal; and the load notes every
//! command prints for the document it opens.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pdfcer_model::document::{DocError, Document};
use pdfcer_model::page_tree::{Page, PageTreeError};

/// The document's pages as [`pdfcer_model::page_tree::pages_tolerant`] reads
/// them, after printing to stderr what the loader decided and each kid the
/// walk skipped. Page numbers count the pages that remain.
///
/// Read-side only: editing commands keep the strict walk.
pub(crate) fn render_pages(input: &Path, doc: &Document) -> Result<Vec<Page>, PageTreeError> {
    disclose_load(input, doc);
    let tolerant = pdfcer_model::page_tree::pages_tolerant(doc)?;
    for repair in &tolerant.repairs {
        let tail = if repair.drops_pages() {
            "; the other pages are kept and page numbers count only them"
        } else {
            ""
        };
        eprintln!("pdfcer: {}: note: {repair}{tail}", input.display());
    }
    Ok(tolerant.pages)
}

/// Input paths whose load notes this process has already printed.
static DISCLOSED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// Prints to stderr what the loader decided while opening `path`: a
/// cross-reference rebuild by scan, then each load anomaly. Silent for a
/// sound file, and printed once per path per process. Stdout and the exit
/// code are not affected.
///
/// Every command that opens an input document reaches this through
/// [`open_path`] or [`open_input_bytes`], so an edit of a recovered file
/// says so just as a read does.
pub(crate) fn disclose_load(path: &Path, doc: &Document) {
    if doc.recovery().is_none() && doc.load_anomalies().is_empty() {
        return;
    }
    if let Ok(mut seen) = DISCLOSED.lock()
        && !seen.insert(path.to_path_buf())
    {
        return;
    }
    if let Some(report) = doc.recovery() {
        crate::inspect::disclose_recovery(path, report);
    }
    crate::inspect::disclose_load_anomalies(path, doc);
}

/// Opens the document at `path` under the CLI load options and the given
/// password, then prints its load notes ([`disclose_load`]).
pub(crate) fn open_path(path: &Path, password: Option<&[u8]>) -> Result<Document, DocError> {
    let doc = Document::load_with_options(path, password, crate::cli::cli_load_options())
        .map(crate::locked_notice::open_policy)?;
    disclose_load(path, &doc);
    Ok(doc)
}

/// [`crate::cli::open_document_bytes`] for the bytes of the input file at
/// `path`, followed by its load notes ([`disclose_load`]). Not for a
/// document the command itself just produced.
pub(crate) fn open_input_bytes(path: &Path, bytes: Vec<u8>) -> Result<Document, DocError> {
    let doc = crate::cli::open_document_bytes(bytes)?;
    disclose_load(path, &doc);
    Ok(doc)
}
