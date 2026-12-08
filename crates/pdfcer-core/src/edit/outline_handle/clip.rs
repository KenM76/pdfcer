//! Copying, cutting and pasting an outline item with its subtree.

use super::{OutlineItems, OutlineItemsMut};
use crate::edit::*;

impl<'a> OutlineItems<'a> {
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
    /// the destination. See [`OutlineClip`](crate::outline::OutlineClip).
    ///
    /// # Errors
    ///
    /// [`EditError::OutlineItemNotFound`] when nothing bears `item_id`.
    pub fn copy_outline_item(
        self,
        item_id: ObjId,
    ) -> Result<crate::outline::OutlineClip, EditError> {
        let this = self.session;
        let outline = crate::outline::read_outline(&this.graph());
        let found = EditSession::find_outline_item(&outline.items, item_id)
            .ok_or(EditError::OutlineItemNotFound { id: item_id.num })?;
        Ok(crate::outline::OutlineClip::new(vec![
            crate::outline::OutlineClipItem::from_item(found),
        ]))
    }
}

impl OutlineItemsMut<'_> {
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
    pub fn cut_outline_item(
        &mut self,
        item_id: ObjId,
    ) -> Result<crate::outline::OutlineClip, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Assemble]) {
            return Err(EditError::DocumentEncrypted);
        }
        let clip = this.outline().copy_outline_item(item_id)?;
        this.outline_mut().delete_outline_item(item_id)?;
        let _ = this.coalesce_last(1, CommandKind::CutSelection);
        Ok(clip)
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
    /// [`OutlineClip::deepest_page`](crate::outline::OutlineClip::deepest_page)
    /// lets a shell say how many will be dropped **before** the press.
    ///
    /// # Errors
    ///
    /// Everything [`Self::add_outline_item`] raises — encryption, an enforced
    /// certification, an exhausted object-number space — plus
    /// [`EditError::SelectionTooLargeForOneUndo`] when the subtree has more
    /// bookmarks than can be folded into a single undo entry.
    pub fn paste_outline_item(
        &mut self,
        clip: &crate::outline::OutlineClip,
        placement: OutlinePlacement,
    ) -> Result<OutlinePasteOutcome, EditError> {
        let this = &mut *self.session;
        if clip.is_empty() {
            return Ok(OutlinePasteOutcome::default());
        }
        // Each bookmark is one `add_outline_item` and possibly one
        // `set_outline_open`, so the ceiling is two commands per item.
        let planned = clip.len().saturating_mul(2);
        if planned > MAX_UNDO_DEPTH {
            return Err(EditError::SelectionTooLargeForOneUndo {
                targets: planned,
                limit: MAX_UNDO_DEPTH,
            });
        }
        let pages = this.page_slots()?.len();
        let mut outcome = OutlinePasteOutcome::default();
        // MEASURED, NOT COUNTED. The first cut of this incremented a
        // counter per intended command -- and `set_outline_open` does not
        // always commit (it returns early when the state already matches), so
        // the count could exceed the commands that actually reached the undo
        // stack. `coalesce_last` then refused to fold (its `undo.len() <
        // count` guard, correctly) and the paste silently became three undo
        // entries. A test caught it; nothing else would have.
        let depth_before = this.core.undo.len();

        // The placement names WHERE the first root goes; every later root and
        // every child hangs off what has already been created, so the
        // placement is consumed once.
        let parent = match placement {
            OutlinePlacement::FirstChild { parent } | OutlinePlacement::LastChild { parent } => {
                parent
            }
            OutlinePlacement::Before { sibling } | OutlinePlacement::After { sibling } => {
                this.outline_parent_of(sibling)
            }
        };
        for item in &clip.items {
            this.paste_outline_subtree(item, parent, pages, &mut outcome)?;
        }
        let committed = this.core.undo.len().saturating_sub(depth_before);
        let _ = this.coalesce_last(committed, CommandKind::PasteOutlineItem);
        Ok(outcome)
    }
}
