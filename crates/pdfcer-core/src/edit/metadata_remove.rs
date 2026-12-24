//! Listing and removing metadata ([`Redactions::metadata_inventory`],
//! [`RedactionsMut::remove_metadata`]).

use super::{Redactions, RedactionsMut};
use std::collections::HashSet;

use super::{CommandKind, EditError, EditSession, LayerContentPolicy};
use crate::crypto::PermissionBit;
use crate::doc_metadata::{
    MetadataInventory, MetadataItemId, MetadataRemoval, MetadataRemoveOptions, Target,
};
use pdfcer_attach::verbs::metadata_stage as stage;

impl EditSession {
    fn remove_by_verb(&mut self, target: &Target, notes: &mut Vec<String>) -> Result<(), String> {
        let text = |e: EditError| e.to_string();
        match target {
            Target::Comment(id) => self
                .annotations_mut()
                .delete_annotation(*id)
                .map(drop)
                .map_err(text),
            Target::Attachment(key) => self.attachments_mut().detach_file(key).map_err(text),
            Target::Layer(id) => self
                .delete_layer(*id, LayerContentPolicy::RemoveContent)
                .map(drop)
                .map_err(text),
            Target::FormData => {
                let reset = self.forms_mut().reset_form(None).map_err(text)?;
                if reset.values_defaulted > 0 {
                    notes.push(format!(
                        "{} form field(s) went back to their default value, which stays in the file",
                        reset.values_defaulted
                    ));
                }
                if reset.skipped_read_only + reset.skipped_signatures > 0 {
                    notes.push(format!(
                        "{} read-only and {} signature field(s) kept their values",
                        reset.skipped_read_only, reset.skipped_signatures
                    ));
                }
                Ok(())
            }
            _ => Err("not removed by a verb".to_owned()),
        }
    }
}

impl<'a> Redactions<'a> {
    /// Every carrier of metadata or hidden information in the document as
    /// it stands in this session; see
    /// [`doc_metadata::metadata_inventory`](crate::doc_metadata::metadata_inventory).
    /// The earlier-revisions item reflects the file as opened.
    #[must_use]
    pub fn metadata_inventory(self) -> MetadataInventory {
        let this = self.session;
        crate::doc_metadata::metadata_inventory(&this.view(), this.core.base.bytes())
    }
}

impl RedactionsMut<'_> {
    /// Remove the items `ids` names, taken from
    /// [`Redactions::metadata_inventory`]. One undo entry.
    ///
    /// - Comments, attachments, hidden layers (with their content) and form
    ///   data go through [`annotations_mut().delete_annotation`](crate::edit::EditSession::annotations_mut), [`attachments_mut().detach_file`](crate::edit::EditSession::attachments_mut),
    ///   [`EditSession::delete_layer`] and `forms_mut().reset_form`; form data resets
    ///   to each field's `/DV` (§12.7.5.3), skipping signatures and
    ///   read-only fields, which is disclosed.
    /// - Every other item deletes its key; objects nothing refers to
    ///   afterwards are deleted too ([`MetadataRemoval::objects_freed`]).
    /// - `document-id` follows [`MetadataRemoveOptions::document_id`], and
    ///   is refused in an encrypted file, whose key derives from it (§7.6.4.3.2).
    /// - `revisions` changes nothing here: earlier revisions leave on a full
    ///   rewrite (`to_full_bytes`), which is also the only save that removes
    ///   anything else, so [`MetadataRemoval::needs_full_rewrite`] is set
    ///   whenever anything was removed.
    ///
    /// An item that fails is reported in [`MetadataRemoval::not_removed`]
    /// and the rest still go; an id not in the inventory is in
    /// [`MetadataRemoval::not_found`].
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`] when the permissions forbid
    /// modifying the document.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::edit::EditSession;
    /// # use pdfcer_core::doc_metadata::MetadataRemoveOptions;
    /// # fn demo(session: &mut EditSession) -> Result<(), Box<dyn std::error::Error>> {
    /// let ids: Vec<_> = session.redaction().metadata_inventory().items.into_iter().map(|i| i.id).collect();
    /// let report = session.redaction_mut().remove_metadata(&ids, &MetadataRemoveOptions::default())?;
    /// assert!(report.not_found.is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn remove_metadata(
        &mut self,
        ids: &[MetadataItemId],
        options: &MetadataRemoveOptions,
    ) -> Result<MetadataRemoval, EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        let listed: HashSet<MetadataItemId> = this
            .redaction()
            .metadata_inventory()
            .items
            .into_iter()
            .map(|i| i.id)
            .collect();
        let mut out = MetadataRemoval::default();
        let mut seen = HashSet::new();
        let mut verbs = Vec::new();
        let mut direct = Vec::new();
        for id in ids.iter().filter(|id| seen.insert(*id)) {
            match id.target().filter(|_| listed.contains(id)) {
                None => out.not_found.push(id.clone()),
                Some(
                    t @ (Target::Comment(_)
                    | Target::Attachment(_)
                    | Target::Layer(_)
                    | Target::FormData),
                ) => {
                    verbs.push((id.clone(), t));
                }
                Some(t) => direct.push((id.clone(), t)),
            }
        }
        let checkpoint = this.checkpoint();
        for (id, target) in verbs {
            let result = this.remove_by_verb(&target, &mut out.disclosures);
            stage::record(&mut out, id, result);
        }
        let mut staged = stage::Staged::default();
        for (id, target) in direct {
            let result = stage::stage_metadata(
                &this.core,
                &target,
                options,
                &mut staged,
                &mut out.disclosures,
            );
            stage::record(&mut out, id, result);
        }
        stage::drop_emptied_info(&this.core, &mut staged);
        out.objects_freed = stage::commit_metadata_edits(this, staged);
        let pushed = this.pushed_since(&checkpoint);
        if !this.coalesce_last(pushed, CommandKind::RemoveMetadata) {
            out.disclosures
                .push("the removal takes more than one undo".to_owned());
        }
        out.needs_full_rewrite = !out.removed.is_empty();
        Ok(out)
    }
}
