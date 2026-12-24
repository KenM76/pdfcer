//! Deprecated forwarders of the redaction verbs' old session names.

use crate::annot_author::RedactAppearance;
use crate::doc_metadata::{
    MetadataInventory, MetadataItemId, MetadataRemoval, MetadataRemoveOptions,
};
use crate::edit::*;
use crate::page_tree::Rect;

impl EditSession {
    /// Forwarder for `RedactionsMut::apply_redactions_deferred`.
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().apply_redactions_deferred`; forwarder: gui"
    )]
    pub fn apply_redactions_deferred(
        &mut self,
    ) -> Result<crate::redact::RedactionReport, crate::redact::RedactError> {
        self.redaction_mut().apply_redactions_deferred()
    }

    /// Forwarder for `Redactions::save_applying_redaction`.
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

    /// Forwarder for `RedactionsMut::add_redaction`.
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

    /// Forwarder for `RedactionsMut::delete_redaction_mark`.
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction_mut().delete_redaction_mark`; forwarder: gui"
    )]
    pub fn delete_redaction_mark(&mut self, annot_id: ObjId) -> Result<(), EditError> {
        self.redaction_mut().delete_redaction_mark(annot_id)
    }

    /// Forwarder for `RedactionsMut::mark_redactions_by_search`.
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

    /// Forwarder for `RedactionsMut::search_and_mark_redactions_styled`.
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

    /// Forwarder for `RedactionsMut::search_and_mark_redactions_by_pattern_styled`.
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

    /// Forwarder for `Redactions::metadata_inventory`.
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction().metadata_inventory`; forwarder: gui"
    )]
    pub fn metadata_inventory(&self) -> MetadataInventory {
        self.redaction().metadata_inventory()
    }

    /// Forwarder for `RedactionsMut::remove_metadata`.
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

    /// Forwarder for `RedactionsMut::mark_redaction_outside`.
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

    /// Forwarder for `Redactions::has_pending_redaction`.
    #[deprecated(
        since = "0.194.0",
        note = "use `redaction().has_pending_redaction`; forwarder: gui"
    )]
    pub fn has_pending_redaction(&self) -> bool {
        self.redaction().has_pending_redaction()
    }
}
