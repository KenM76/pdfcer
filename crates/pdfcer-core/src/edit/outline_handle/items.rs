//! Adding, retitling, opening and deleting outline (bookmark) items.

use super::OutlineItemsMut;
use crate::edit::*;
use pdfcer_annot::verbs::outline as verbs;

impl OutlineItemsMut<'_> {
    /// Rename an existing outline item — its `/Title` (`Pass 156.0`).
    ///
    /// The commonest bookmark edit and the one with no structural risk: a
    /// title is a text string (§7.9.2) on one dictionary, and nothing in the
    /// `/First`/`/Last`/`/Next`/`/Prev`/`/Count` machinery depends on it.
    ///
    /// Encoded through `crate::textstring`, so non-ASCII titles survive.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`], the certification gate, and
    /// [`EditError::NotADictionary`] if the id is not an outline item.
    pub fn set_outline_title(&mut self, item_id: ObjId, title: &str) -> Result<(), EditError> {
        Ok(verbs::set_outline_title(self.session, item_id, title)?)
    }

    /// Delete an outline item **and everything under it** (`Pass 156.0`).
    ///
    /// # Why the subtree goes too, rather than being promoted
    ///
    /// Acrobat deletes the subtree, and the alternative is worse than it
    /// sounds: promoting orphaned children to the deleted item's parent
    /// silently *reorganises* a document's navigation, and an operator who
    /// deleted one chapter heading would find its ten sections spliced into
    /// the top level. Deleting what was asked for is the predictable act.
    ///
    /// # What has to stay consistent, and why this is not a `remove` call
    ///
    /// An outline is a doubly-linked sibling chain inside a tree
    /// (§12.3.3 Tables 152–153). Removing one node touches **five** other
    /// dictionaries at least:
    ///
    /// * the previous sibling's `/Next` (or the parent's `/First` if none),
    /// * the next sibling's `/Prev` (or the parent's `/Last` if none),
    /// * every OPEN ancestor's `/Count`, by the number of visible items lost,
    /// * the root's `/Count`, which counts a different quantity.
    ///
    /// Leave any one and the tree is still parseable but wrong — a reader
    /// walks `/First` then `/Next` and either stops early or revisits.
    ///
    /// # Errors
    ///
    /// As [`Self::set_outline_title`], plus a refusal if `item_id` is the
    /// outline ROOT: the root is not an item, has no `/Parent`, and deleting
    /// it means deleting the outline — a different act with a different verb.
    pub fn delete_outline_item(&mut self, item_id: ObjId) -> Result<usize, EditError> {
        Ok(verbs::delete_outline_item(self.session, item_id)?)
    }

    /// Append a bookmark to the document outline (§12.3.3), creating the
    /// outline itself if the document has none. Returns the new item's
    /// [`ObjId`]. One undo entry.
    ///
    /// `parent` is `None` for a top-level bookmark, or an existing item's id
    /// to nest under. The item is appended **last** among its siblings, which
    /// is the order a shell rebuilding a subtree top-down reads them in.
    ///
    /// # `/Count` IS TWO DIFFERENT QUANTITIES
    ///
    /// The spec digest opens with this because it is the single easiest
    /// thing here to get wrong:
    ///
    /// | | root `/Outlines` | an item |
    /// |---|---|---|
    /// | `/Count` counts | visible items at **every** level, **including** top-level | visible **descendants**, **excluding** itself |
    /// | absent means | no open items | the item is a **leaf** |
    ///
    /// On an item the **sign carries the open/closed state** — there is no
    /// `/Open` key, so the sign is the only carrier. Positive is open;
    /// negative is closed, the magnitude being the count it *would* have if
    /// opened, which is how a file preserves a collapsed subtree's expansion
    /// state across a save.
    ///
    /// # What that means for propagation, which is the whole of the work
    ///
    /// A new item is visible only if **every** ancestor is open, so the count
    /// does not simply increment all the way to the root:
    ///
    /// - the immediate parent's **magnitude** always gains 1 — a closed
    ///   parent's count is what it *would* be, so it grows too;
    /// - an ancestor above gains 1 only while every node **between** it and
    ///   the new item is open — a closed node contributes exactly 1 (itself)
    ///   to its own parent no matter how large its subtree becomes, so the
    ///   walk stops at the first closed node;
    /// - the root gains 1 on that same condition.
    ///
    /// A parent that was a **leaf** gains `/Count 1` and so becomes **open**.
    /// That is an authoring choice, not a spec requirement: the alternative
    /// is adding a child into a collapsed parent, which hides the thing the
    /// operator just made.
    ///
    /// # Errors
    ///
    /// - [`EditError::OutlineItemNotFound`] — `parent` is not an outline item
    ///   in this document. Refused rather than silently re-parented to the
    ///   root, which would put the bookmark somewhere nobody asked for.
    /// - [`EditError::UnsupportedDestination`] — a destination pdfcer cannot
    ///   author. [`Destination::Page`](crate::outline::Destination::Page) and
    ///   [`Destination::Named`](crate::outline::Destination::Named) are
    ///   written; `Remote`, `UnmappedPage` and `NonNavigation` are refused
    ///   **by name** rather than dropped, because a bookmark that scrolls
    ///   nowhere still looks like a working bookmark.
    /// - [`EditError::NamedDestinationNotFound`] — a `Named` destination
    ///   whose key nothing defines. Define it first with
    ///   [`LinksMut::add_named_destination`]; the order is the caller's to
    ///   choose, and refusing a forward reference is what keeps a bookmark
    ///   from silently pointing at nothing.
    /// - [`EditError::PageOutOfRange`] — the destination names a page the
    ///   document does not have.
    /// - The encryption and certification guards.
    pub fn add_outline_item(
        &mut self,
        parent: Option<ObjId>,
        title: &str,
        destination: Option<crate::outline::Destination>,
    ) -> Result<ObjId, EditError> {
        let named = |s: &EditSession, name: &[u8]| s.named_destination_reference(name).ok();
        let dest = destination.as_ref();
        Ok(verbs::add_outline_item(
            self.session,
            parent,
            title,
            dest,
            &named,
        )?)
    }

    /// Expand or collapse a bookmark, preserving the count it would have if
    /// opened (`Pass 161.0`). One undo entry. Returns whether anything
    /// changed.
    ///
    /// # Why this is a verb and not a flag on [`Self::move_outline_item`]
    ///
    /// Acrobat's behaviour on a move into a collapsed parent is unsourced, and
    /// both answers are defensible. A shell wanting reveal-on-drop calls both
    /// verbs and gets two undo entries, so the expansion can be undone alone.
    ///
    /// # `/Count` is two quantities and this touches both
    ///
    /// On the item, the **sign** carries the state and the magnitude is what
    /// would be visible (§12.3.3 Table 153). Flipping the sign therefore
    /// changes what the item contributes to its parent by exactly the
    /// magnitude: a closed node contributes 1 (itself); an open one
    /// contributes `1 + magnitude`. So expanding a node with magnitude 7 adds
    /// **7** to every ancestor up to the first closed one — not 1, and not 8.
    ///
    /// # A leaf is not "collapsed"
    ///
    /// An item with no descendants carries no `/Count` at all (Table 153
    /// makes it *"required if the item has any descendants"*), and there is
    /// nothing to expand or collapse. Reported as `false` — no change — not
    /// as an error: asking a leaf to expand is what a "collapse all" sweep
    /// does to every row it walks, and refusing would make the sweep's caller
    /// filter first for no gain.
    ///
    /// # Errors
    ///
    /// As [`Self::move_outline_item`]: the encryption and certification
    /// guards, [`EditError::NotADictionary`], and
    /// [`EditError::OutlineRootIsNotAnItem`] — the ROOT's `/Count` is the
    /// other quantity (it counts visible items at every level and *"cannot be
    /// negative"*), so it has no open/closed state to set.
    pub fn set_outline_open(&mut self, item_id: ObjId, open: bool) -> Result<bool, EditError> {
        Ok(verbs::set_outline_open(self.session, item_id, open)?)
    }
}
