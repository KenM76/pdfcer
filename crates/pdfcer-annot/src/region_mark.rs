//! A region a visual comparison found changed, placed in a page's user
//! space: the input to `pdfcer-core`'s `compare::mark_regions`.
//!
//! Defined here rather than in core so a renderer can produce one without
//! core; core re-exports it under `compare`.

use pdfcer_model::page_tree::Rect;

/// What a region mark says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RegionKind {
    /// The page's appearance changed here: an orange revision cloud.
    Changed,
    /// The whole page has no counterpart in the old document: a blue frame
    /// just inside `rect`.
    InsertedPage,
}

/// One region to mark.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RegionMark {
    /// 0-based page of the session's document.
    pub page: usize,
    /// The region (or, for [`RegionKind::InsertedPage`], the page box) in
    /// the page's default user space.
    pub rect: Rect,
    /// Which mark to draw.
    pub kind: RegionKind,
    /// The annotation's note.
    pub note: String,
}

impl RegionMark {
    /// A changed region.
    #[must_use]
    pub fn changed(page: usize, rect: Rect, note: impl Into<String>) -> Self {
        Self {
            page,
            rect,
            kind: RegionKind::Changed,
            note: note.into(),
        }
    }

    /// A page only the new document has; `page_box` is its crop box.
    #[must_use]
    pub fn inserted_page(page: usize, page_box: Rect, note: impl Into<String>) -> Self {
        Self {
            page,
            rect: page_box,
            kind: RegionKind::InsertedPage,
            note: note.into(),
        }
    }
}
