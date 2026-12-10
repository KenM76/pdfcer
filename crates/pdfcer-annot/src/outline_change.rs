//! Where the outline verbs of `pdfcer_core::edit::OutlineItemsMut` put a
//! bookmark and what they report, re-exported from `pdfcer_core::edit` under
//! their existing paths.

use pdfcer_model::object::ObjId;

/// Where a bookmark should land when `OutlineItemsMut::move_outline_item`
/// moves it, or `paste_outline_item` pastes it.
///
/// Anchors are object ids, not indices: an outline's siblings are a linked
/// list (ISO 32000-1 §12.3.3 Table 153), so an index would be a count that
/// goes stale when any sibling is added or removed. A bookmark that still
/// exists is still a valid anchor; one that does not is refused with
/// `EditError::OutlineItemNotFound`.
///
/// Reordering is [`Self::Before`] / [`Self::After`] a current sibling;
/// re-parenting (nesting or promoting) is [`Self::FirstChild`] /
/// [`Self::LastChild`] of the new parent, or `Before`/`After` a bookmark
/// that lives elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OutlinePlacement {
    /// Become the **first** child of `parent`, or the first top-level
    /// bookmark when `parent` is `None`.
    FirstChild {
        /// The destination parent, or `None` for the outline root.
        parent: Option<ObjId>,
    },
    /// Become the **last** child of `parent`, or the last top-level bookmark
    /// when `parent` is `None`. This is where
    /// `OutlineItemsMut::add_outline_item` puts a new item.
    LastChild {
        /// The destination parent, or `None` for the outline root.
        parent: Option<ObjId>,
    },
    /// Become the sibling immediately **before** `sibling`, under whatever
    /// parent `sibling` currently has.
    Before {
        /// The bookmark to land in front of.
        sibling: ObjId,
    },
    /// Become the sibling immediately **after** `sibling`, under whatever
    /// parent `sibling` currently has.
    After {
        /// The bookmark to land behind.
        sibling: ObjId,
    },
}

/// What `OutlineItemsMut::move_outline_item` did: whether the bookmark went
/// anywhere, and how much navigation travelled with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct OutlineMove {
    /// Whether anything was written. `false` means the requested placement is
    /// where the bookmark already was; no objects changed and no undo entry
    /// was created.
    pub moved: bool,
    /// The parent the bookmark had before the move. Equal to `to_parent` on a
    /// pure reorder.
    pub from_parent: ObjId,
    /// The parent the bookmark has after the move.
    pub to_parent: ObjId,
    /// Whether the move crossed parents (`from_parent != to_parent`) rather
    /// than reordering within one.
    pub reparented: bool,
    /// How many items the move carried for `/Count` purposes: the bookmark
    /// itself plus its **visible** descendants. A collapsed bookmark reports
    /// `1` however large its subtree is, per §12.3.3 Table 153's sign
    /// convention.
    pub visible_items: usize,
}

/// What pasting a bookmark subtree did.
///
/// A shell must surface the second count: a bookmark whose destination was
/// dropped still appears in the panel and simply does nothing when clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct OutlinePasteOutcome {
    /// How many bookmarks arrived, counting every descendant.
    pub items_pasted: usize,
    /// How many arrived **without their destination**, because it named a
    /// page this document does not have.
    ///
    /// Not clamped to the last page: a bookmark that navigates confidently to
    /// the wrong place is worse than one that plainly does not navigate, and
    /// §12.3.3 permits an item with no destination.
    ///
    /// Ask
    /// [`OutlineClip::deepest_page`](crate::outline::OutlineClip::deepest_page)
    /// **before** the press to say this number in advance rather than after.
    pub destinations_dropped: usize,
}
