//! The outline (bookmark) feature handles, defined in `pdfcer-annot` over
//! `OutlineHost` and fixed to `EditSession` here: `session.outline()`
//! (copying an item) and `session.outline_mut()` (edits).
//! Behaviour is that of the session verbs replaced, whose `#[deprecated]`
//! forwarders go when `pdfcer-gui` reports the migration (decision 234 item 3a).

use crate::edit::*;
use pdfcer_annot::verbs::outline as verbs;

/// Read-only verbs; a `Copy` borrow from [`EditSession::outline`].
pub type OutlineItems<'a> = verbs::OutlineItems<'a, EditSession>;

/// Edits, from [`EditSession::outline_mut`].
pub type OutlineItemsMut<'a> = verbs::OutlineItemsMut<'a, EditSession>;

impl verbs::OutlineHost for EditSession {
    type Error = EditError;

    fn named_destination_object(&self, name: &[u8]) -> Option<Object> {
        self.named_destination_reference(name).ok()
    }
}

impl EditSession {
    /// The read-only outline verbs of this session.
    pub const fn outline(&self) -> OutlineItems<'_> {
        OutlineItems::new(self)
    }

    /// The outline edits of this session.
    pub const fn outline_mut(&mut self) -> OutlineItemsMut<'_> {
        OutlineItemsMut::new(self)
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`OutlineItemsMut::set_outline_title`].
    #[deprecated(
        since = "0.194.0",
        note = "use `outline_mut().set_outline_title`; forwarder: gui"
    )]
    pub fn set_outline_title(&mut self, item_id: ObjId, title: &str) -> Result<(), EditError> {
        self.outline_mut().set_outline_title(item_id, title)
    }

    /// Forwarder for [`OutlineItemsMut::delete_outline_item`].
    #[deprecated(
        since = "0.194.0",
        note = "use `outline_mut().delete_outline_item`; forwarder: gui"
    )]
    pub fn delete_outline_item(&mut self, item_id: ObjId) -> Result<usize, EditError> {
        self.outline_mut().delete_outline_item(item_id)
    }

    /// Forwarder for [`OutlineItemsMut::add_outline_item`].
    #[deprecated(
        since = "0.194.0",
        note = "use `outline_mut().add_outline_item`; forwarder: gui"
    )]
    pub fn add_outline_item(
        &mut self,
        parent: Option<ObjId>,
        title: &str,
        destination: Option<crate::outline::Destination>,
    ) -> Result<ObjId, EditError> {
        self.outline_mut()
            .add_outline_item(parent, title, destination)
    }

    /// Forwarder for [`OutlineItemsMut::set_outline_open`].
    #[deprecated(
        since = "0.194.0",
        note = "use `outline_mut().set_outline_open`; forwarder: gui"
    )]
    pub fn set_outline_open(&mut self, item_id: ObjId, open: bool) -> Result<bool, EditError> {
        self.outline_mut().set_outline_open(item_id, open)
    }

    /// Forwarder for [`OutlineItemsMut::move_outline_item`].
    #[deprecated(
        since = "0.194.0",
        note = "use `outline_mut().move_outline_item`; forwarder: gui"
    )]
    pub fn move_outline_item(
        &mut self,
        item_id: ObjId,
        to: OutlinePlacement,
    ) -> Result<OutlineMove, EditError> {
        self.outline_mut().move_outline_item(item_id, to)
    }

    /// Forwarder for [`OutlineItems::copy_outline_item`].
    #[deprecated(
        since = "0.194.0",
        note = "use `outline().copy_outline_item`; forwarder: gui"
    )]
    pub fn copy_outline_item(
        &self,
        item_id: ObjId,
    ) -> Result<crate::outline::OutlineClip, EditError> {
        self.outline().copy_outline_item(item_id)
    }

    /// Forwarder for [`OutlineItemsMut::cut_outline_item`].
    #[deprecated(
        since = "0.194.0",
        note = "use `outline_mut().cut_outline_item`; forwarder: gui"
    )]
    pub fn cut_outline_item(
        &mut self,
        item_id: ObjId,
    ) -> Result<crate::outline::OutlineClip, EditError> {
        self.outline_mut().cut_outline_item(item_id)
    }

    /// Forwarder for [`OutlineItemsMut::paste_outline_item`].
    #[deprecated(
        since = "0.194.0",
        note = "use `outline_mut().paste_outline_item`; forwarder: gui"
    )]
    pub fn paste_outline_item(
        &mut self,
        clip: &crate::outline::OutlineClip,
        placement: OutlinePlacement,
    ) -> Result<OutlinePasteOutcome, EditError> {
        self.outline_mut().paste_outline_item(clip, placement)
    }
}
