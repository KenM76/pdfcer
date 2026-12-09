//! The page boxes one command can edit (ISO 32000-2 §14.11.2, Table 30).

use pdfcer_model::page_tree::Rect;

use crate::page_change::{CropBoxChange, CropBoxEdit, CropBoxEntry};

/// Which page boundary a [`PageBoxEdit`] changes (§14.11.2).
///
/// `/CropBox` is inheritable (§7.7.3.4); the other three are not, and each
/// defaults to the page's crop box when absent (Table 30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum PageBox {
    /// `/CropBox`: the region a reader shows and prints.
    Crop,
    /// `/BleedBox`: the region production output is clipped to.
    Bleed,
    /// `/TrimBox`: the intended finished page after trimming.
    Trim,
    /// `/ArtBox`: the extent of the page's meaningful content.
    Art,
}

impl PageBox {
    /// The page-dictionary key, e.g. `"TrimBox"`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Crop => "CropBox",
            Self::Bleed => "BleedBox",
            Self::Trim => "TrimBox",
            Self::Art => "ArtBox",
        }
    }
}

/// One box change on one page, for `PageOpsMut::set_page_boxes`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PageBoxEdit {
    /// The 0-based page index.
    pub page_index: usize,
    /// The box to change.
    pub target: PageBox,
    /// Set a rectangle (default user space) or reset to the default.
    pub edit: CropBoxEdit,
}

impl PageBoxEdit {
    /// A change of `target` on page `page_index`.
    pub const fn new(page_index: usize, target: PageBox, edit: CropBoxEdit) -> Self {
        Self {
            page_index,
            target,
            edit,
        }
    }
}

/// What `PageOpsMut::set_page_boxes` did to one box on one page.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PageBoxChange {
    /// The 0-based page index.
    pub page_index: usize,
    /// The box changed.
    pub target: PageBox,
    /// The effective box before the call: the written box ∩ the media box,
    /// or its default (the media box for crop, the crop box otherwise).
    pub before: Rect,
    /// The effective box after the call.
    pub after: Rect,
    /// How the page's own entry ended up expressed. Bleed, trim and art
    /// are not inheritable, so they never report
    /// [`CropBoxEntry::InheritedSoOwnEntryRemoved`].
    pub entry: CropBoxEntry,
    /// The requested rectangle overhangs the media box, so [`Self::after`]
    /// is its intersection with the sheet (§14.11.2.1). Written as asked.
    pub overhangs_media_box: bool,
}

impl PageBoxChange {
    /// The crop-box outcome in the shape the other boxes report, so one verb
    /// can serve all five.
    pub(crate) fn from_crop(change: CropBoxChange) -> Self {
        Self {
            page_index: change.page_index,
            target: PageBox::Crop,
            before: change.before,
            after: change.after,
            entry: change.entry,
            overhangs_media_box: change.overhangs_media_box,
        }
    }
}
