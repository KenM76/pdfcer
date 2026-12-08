//! The link feature handle: link annotations, their targets and borders, and
//! named destinations, reached as `session.links()` (queries) or
//! `session.links_mut()` (edits). The link verbs' bodies stay beside their
//! types in `edit/link.rs`.
//! Behaviour is that of the session verbs replaced, whose `#[deprecated]`
//! forwarders go when `pdfcer-gui` reports the migration (decision 234 item 3a).

mod named_dest;

use crate::edit::*;

/// Read-only verbs; a `Copy` borrow from [`EditSession::links`].
#[derive(Debug, Clone, Copy)]
pub struct Links<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Edits, from [`EditSession::links_mut`].
#[derive(Debug)]
pub struct LinksMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The read-only links verbs of this session.
    pub const fn links(&self) -> Links<'_> {
        Links { session: self }
    }

    /// The links edits of this session.
    pub const fn links_mut(&mut self) -> LinksMut<'_> {
        LinksMut { session: self }
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`LinksMut::add_named_destination`].
    #[deprecated(
        since = "0.194.0",
        note = "use `links_mut().add_named_destination`; forwarder: gui"
    )]
    pub fn add_named_destination(
        &mut self,
        name: &[u8],
        destination: crate::outline::Destination,
    ) -> Result<(), EditError> {
        self.links_mut().add_named_destination(name, destination)
    }

    /// Forwarder for [`LinksMut::add_link`].
    #[deprecated(since = "0.194.0", note = "use `links_mut().add_link`; forwarder: gui")]
    pub fn add_link(
        &mut self,
        page_index: usize,
        rect: crate::page_tree::Rect,
        target: &LinkTarget,
        border: Option<&LinkBorder>,
    ) -> Result<ObjId, EditError> {
        self.links_mut().add_link(page_index, rect, target, border)
    }

    /// Forwarder for [`LinksMut::set_link_target`].
    #[deprecated(
        since = "0.194.0",
        note = "use `links_mut().set_link_target`; forwarder: gui"
    )]
    pub fn set_link_target(
        &mut self,
        annot_id: ObjId,
        target: &LinkTarget,
    ) -> Result<LinkTargetChange, EditError> {
        self.links_mut().set_link_target(annot_id, target)
    }

    /// Forwarder for [`LinksMut::set_link_border`].
    #[deprecated(
        since = "0.194.0",
        note = "use `links_mut().set_link_border`; forwarder: gui"
    )]
    pub fn set_link_border(
        &mut self,
        annot_id: ObjId,
        border: Option<&LinkBorder>,
    ) -> Result<LinkBorderChange, EditError> {
        self.links_mut().set_link_border(annot_id, border)
    }

    /// Forwarder for [`Links::link`].
    #[deprecated(since = "0.194.0", note = "use `links().link`; forwarder: gui")]
    pub fn link(&self, annot_id: ObjId) -> Result<LinkReading, EditError> {
        self.links().link(annot_id)
    }
}
