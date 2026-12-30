//! The page list for commands that only render or export pixels: a damaged
//! page-tree kid is skipped and said, never fatal (`Pass 970.0`).

use std::path::Path;

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{Page, PageTreeError};

/// The document's pages as [`pdfcer_model::page_tree::pages_tolerant`] reads
/// them, after printing to stderr what the loader decided and each kid the
/// walk skipped. Page numbers count the pages that remain.
///
/// Read-side only: editing commands keep the strict walk.
pub(crate) fn render_pages(input: &Path, doc: &Document) -> Result<Vec<Page>, PageTreeError> {
    crate::inspect::disclose_load_anomalies(input, doc);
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
