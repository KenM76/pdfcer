//! Copying, cutting and pasting an outline item with its subtree.

use super::{OutlineHost, OutlineItems, OutlineItemsMut};
use crate::outline::OutlineClip;
use crate::outline_change::{OutlinePasteOutcome, OutlinePlacement};
use crate::verbs::outline as verbs;
use pdfcer_model::object::ObjId;

impl<H: OutlineHost> OutlineItems<'_, H> {
    /// **Copy a bookmark and everything under it** (`Pass 172.0`).
    ///
    /// Acrobat cannot do this between two documents at all — Adobe's own
    /// documentation says *"Bookmarks can't be copied directly … from one file
    /// to another."* This is an exceed over the parity reference, not a catch-up.
    ///
    /// The clip carries the **logical** subtree — title, destination, open
    /// state, colour and style flags, recursively — because an outline item's
    /// dictionary is all back-pointers (`/Parent`, `/Prev`, `/Next`, `/First`,
    /// `/Last`) and carrying those would carry a shape that means nothing in
    /// the destination. See [`OutlineClip`](OutlineClip).
    ///
    /// # Errors
    ///
    /// `EditError::OutlineItemNotFound` when nothing bears `item_id`.
    pub fn copy_outline_item(self, item_id: ObjId) -> Result<OutlineClip, H::Error> {
        Ok(verbs::copy_outline_item(self.session.core(), item_id)?)
    }
}

impl<H: OutlineHost> OutlineItemsMut<'_, H> {
    /// **Cut a bookmark and everything under it** — copy it and remove it, as
    /// ONE undo entry (`Pass 172.0`).
    ///
    /// The copy runs first, so a subtree that cannot be carried is refused
    /// with nothing deleted.
    ///
    /// # Errors
    ///
    /// Everything [`OutlineItems::copy_outline_item`] and
    /// [`Self::delete_outline_item`] raise.
    pub fn cut_outline_item(&mut self, item_id: ObjId) -> Result<OutlineClip, H::Error> {
        Ok(verbs::cut_outline_item(self.session, item_id)?)
    }

    /// **Paste a bookmark subtree** into this document's outline
    /// (`Pass 172.0`).
    ///
    /// ONE undo entry, however many bookmarks arrive.
    ///
    /// # A destination naming a page this document does not have is DROPPED
    ///
    /// Not clamped to the last page. Clamping would produce a bookmark that
    /// navigates confidently to the wrong place; §12.3.3 permits an item with
    /// no destination (a pure grouping entry), so a destination-less bookmark
    /// is a legal, honest shape and a wrong destination is not.
    ///
    /// [`OutlineClip::deepest_page`](OutlineClip::deepest_page)
    /// lets a shell say how many will be dropped **before** the press.
    ///
    /// # Errors
    ///
    /// Everything [`Self::add_outline_item`] raises — encryption, an enforced
    /// certification, an exhausted object-number space — plus
    /// `EditError::SelectionTooLargeForOneUndo` when the subtree has more
    /// bookmarks than can be folded into a single undo entry.
    pub fn paste_outline_item(
        &mut self,
        clip: &OutlineClip,
        placement: OutlinePlacement,
    ) -> Result<OutlinePasteOutcome, H::Error> {
        Ok(verbs::paste_outline_item(self.session, clip, placement)?)
    }
}
