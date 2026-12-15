//! Why a page scale is refused before anything is written.

/// A refusal of `pdfcer_core::edit::PageOpsMut::scale_pages` that the operator
/// can act on; each is raised before any page is rewritten, so the document
/// is unchanged.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ScaleRefusal {
    /// A selected page carries a `/Redact` mark whose `/Rect` or
    /// `/QuadPoints` cannot be mapped in full to numbers a PDF real can hold
    /// (a string, an odd count, a value that overflows).
    ///
    /// The quadrilaterals say what a redaction removes (ISO 32000-2
    /// §12.5.6.23); leaving them behind while the content moves would make
    /// the mark remove the wrong area.
    #[error(
        "page {} has a redaction mark whose area can't be moved with the page: apply or \
         redraw it first",
        page_index + 1
    )]
    Redaction {
        /// 0-based page index.
        page_index: usize,
    },
}
