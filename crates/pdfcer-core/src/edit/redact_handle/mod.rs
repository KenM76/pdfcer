//! The redaction feature handle: marking areas, marking from a search or a
//! pattern, applying marks, and listing or removing hidden metadata, reached
//! as `session.redaction()` (queries and the redacting save) or
//! `session.redaction_mut()` (edits). The names collide with no other
//! [`EditSession`] method.
//!
//! Applying a redaction is the one exception to minimal-diff saving: the
//! covered content is removed, not hidden (`ARCHITECTURE.md` §5). Each verb
//! keeps a `#[deprecated]` forwarder of its old name on [`EditSession`],
//! deleted when `pdfcer-gui` reports the migration (decision 234 item 3a).

mod apply;
mod error;
mod mark;
mod search;
mod state;

use crate::annot_author::RedactAppearance;
use crate::doc_metadata::{
    MetadataInventory, MetadataItemId, MetadataRemoval, MetadataRemoveOptions,
};
use crate::edit::*;
use crate::page_tree::Rect;

/// Read-only redaction queries on an [`EditSession`], and the save that
/// applies pending marks to its output only.
///
/// A `Copy` borrow; obtain it with [`EditSession::redaction`].
#[derive(Debug, Clone, Copy)]
pub struct Redactions<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Redaction edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::redaction_mut`].
#[derive(Debug)]
pub struct RedactionsMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
}

impl EditSession {
    /// The redaction queries of this session.
    pub const fn redaction(&self) -> Redactions<'_> {
        Redactions { session: self }
    }

    /// The redaction edits of this session.
    pub const fn redaction_mut(&mut self) -> RedactionsMut<'_> {
        RedactionsMut { session: self }
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`RedactionsMut::apply_redactions`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().apply_redactions`; forwarder: gui"
    )]
    pub fn apply_redactions(
        &mut self,
    ) -> Result<crate::redact::RedactionReport, crate::redact::RedactError> {
        self.redaction_mut().apply_redactions()
    }

    /// Forwarder for [`RedactionsMut::apply_redactions_deferred`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().apply_redactions_deferred`; forwarder: gui"
    )]
    pub fn apply_redactions_deferred(
        &mut self,
    ) -> Result<crate::redact::RedactionReport, crate::redact::RedactError> {
        self.redaction_mut().apply_redactions_deferred()
    }

    /// Forwarder for [`Redactions::save_applying_redaction`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction().save_applying_redaction`; forwarder: gui"
    )]
    pub fn save_applying_redaction(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, crate::redact::RedactionReport), crate::redact::RedactError> {
        self.redaction().save_applying_redaction(options)
    }

    /// Forwarder for [`RedactionsMut::add_redaction`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().add_redaction`; forwarder: gui"
    )]
    pub fn add_redaction(
        &mut self,
        page_index: usize,
        spec: &annot_author::RedactSpec,
    ) -> Result<ObjId, EditError> {
        self.redaction_mut().add_redaction(page_index, spec)
    }

    /// Forwarder for [`RedactionsMut::delete_redaction_mark`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().delete_redaction_mark`; forwarder: gui"
    )]
    pub fn delete_redaction_mark(&mut self, annot_id: ObjId) -> Result<(), EditError> {
        self.redaction_mut().delete_redaction_mark(annot_id)
    }

    /// Forwarder for [`RedactionsMut::mark_redactions_by_search`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().mark_redactions_by_search`; forwarder: gui"
    )]
    pub fn mark_redactions_by_search(
        &mut self,
        query: &str,
        case_insensitive: bool,
    ) -> Result<Vec<ObjId>, EditError> {
        self.redaction_mut()
            .mark_redactions_by_search(query, case_insensitive)
    }

    /// Forwarder for [`RedactionsMut::mark_redactions_by_search_with`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().mark_redactions_by_search_with`; forwarder: gui"
    )]
    pub fn mark_redactions_by_search_with(
        &mut self,
        query: &str,
        options: &TextSearchOptions,
    ) -> Result<Vec<ObjId>, EditError> {
        self.redaction_mut()
            .mark_redactions_by_search_with(query, options)
    }

    /// Forwarder for [`RedactionsMut::mark_redactions_by_search_styled`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().mark_redactions_by_search_styled`; forwarder: gui"
    )]
    pub fn mark_redactions_by_search_styled(
        &mut self,
        query: &str,
        options: &TextSearchOptions,
        appearance: &crate::annot_author::RedactAppearance,
    ) -> Result<Vec<ObjId>, EditError> {
        self.redaction_mut()
            .mark_redactions_by_search_styled(query, options, appearance)
    }

    /// Forwarder for [`RedactionsMut::search_and_mark_redactions`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().search_and_mark_redactions`; forwarder: gui"
    )]
    pub fn search_and_mark_redactions(
        &mut self,
        query: &str,
        options: &TextSearchOptions,
    ) -> Result<RedactionMarking, EditError> {
        self.redaction_mut()
            .search_and_mark_redactions(query, options)
    }

    /// Forwarder for [`RedactionsMut::search_and_mark_redactions_styled`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().search_and_mark_redactions_styled`; forwarder: gui"
    )]
    pub fn search_and_mark_redactions_styled(
        &mut self,
        query: &str,
        options: &TextSearchOptions,
        appearance: &crate::annot_author::RedactAppearance,
    ) -> Result<RedactionMarking, EditError> {
        self.redaction_mut()
            .search_and_mark_redactions_styled(query, options, appearance)
    }

    /// Forwarder for [`RedactionsMut::mark_redactions_by_pattern`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().mark_redactions_by_pattern`; forwarder: gui"
    )]
    pub fn mark_redactions_by_pattern(
        &mut self,
        pattern: &str,
        case_insensitive: bool,
    ) -> Result<Vec<ObjId>, EditError> {
        self.redaction_mut()
            .mark_redactions_by_pattern(pattern, case_insensitive)
    }

    /// Forwarder for [`RedactionsMut::mark_redactions_by_pattern_styled`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().mark_redactions_by_pattern_styled`; forwarder: gui"
    )]
    pub fn mark_redactions_by_pattern_styled(
        &mut self,
        pattern: &str,
        case_insensitive: bool,
        appearance: &crate::annot_author::RedactAppearance,
    ) -> Result<Vec<ObjId>, EditError> {
        self.redaction_mut().mark_redactions_by_pattern_styled(
            pattern,
            case_insensitive,
            appearance,
        )
    }

    /// Forwarder for [`RedactionsMut::search_and_mark_redactions_by_pattern`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().search_and_mark_redactions_by_pattern`; forwarder: gui"
    )]
    pub fn search_and_mark_redactions_by_pattern(
        &mut self,
        pattern: &str,
        case_insensitive: bool,
    ) -> Result<RedactionMarking, EditError> {
        self.redaction_mut()
            .search_and_mark_redactions_by_pattern(pattern, case_insensitive)
    }

    /// Forwarder for [`RedactionsMut::search_and_mark_redactions_by_pattern_styled`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().search_and_mark_redactions_by_pattern_styled`; forwarder: gui"
    )]
    pub fn search_and_mark_redactions_by_pattern_styled(
        &mut self,
        pattern: &str,
        case_insensitive: bool,
        appearance: &crate::annot_author::RedactAppearance,
    ) -> Result<RedactionMarking, EditError> {
        self.redaction_mut()
            .search_and_mark_redactions_by_pattern_styled(pattern, case_insensitive, appearance)
    }

    /// Forwarder for [`Redactions::metadata_inventory`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction().metadata_inventory`; forwarder: gui"
    )]
    pub fn metadata_inventory(&self) -> MetadataInventory {
        self.redaction().metadata_inventory()
    }

    /// Forwarder for [`RedactionsMut::remove_metadata`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().remove_metadata`; forwarder: gui"
    )]
    pub fn remove_metadata(
        &mut self,
        ids: &[MetadataItemId],
        options: &MetadataRemoveOptions,
    ) -> Result<MetadataRemoval, EditError> {
        self.redaction_mut().remove_metadata(ids, options)
    }

    /// Forwarder for [`RedactionsMut::mark_redaction_outside`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().mark_redaction_outside`; forwarder: gui"
    )]
    pub fn mark_redaction_outside(
        &mut self,
        page_index: usize,
        keep: Rect,
        appearance: &RedactAppearance,
    ) -> Result<ObjId, EditError> {
        self.redaction_mut()
            .mark_redaction_outside(page_index, keep, appearance)
    }

    /// Forwarder for [`Redactions::residual_scope`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction().residual_scope`; forwarder: gui"
    )]
    pub const fn residual_scope(&self) -> crate::redact::ResidualScope {
        self.redaction().residual_scope()
    }

    /// Forwarder for [`Redactions::has_applied_redaction`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction().has_applied_redaction`; forwarder: gui"
    )]
    pub const fn has_applied_redaction(&self) -> bool {
        self.redaction().has_applied_redaction()
    }

    /// Forwarder for [`Redactions::has_pending_redaction`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction().has_pending_redaction`; forwarder: gui"
    )]
    pub const fn has_pending_redaction(&self) -> bool {
        self.redaction().has_pending_redaction()
    }

    /// Forwarder for [`RedactionsMut::set_residual_scope`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().set_residual_scope`; forwarder: gui"
    )]
    pub const fn set_residual_scope(&mut self, scope: crate::redact::ResidualScope) {
        self.redaction_mut().set_residual_scope(scope);
    }

    /// Forwarder for [`RedactionsMut::cancel_pending_redaction`].
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().cancel_pending_redaction`; forwarder: gui"
    )]
    pub const fn cancel_pending_redaction(&mut self) {
        self.redaction_mut().cancel_pending_redaction();
    }
}
