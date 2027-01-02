//! Listing and removing metadata ([`Redactions::metadata_inventory`],
//! [`RedactionsMut::remove_metadata`]).

use super::{Redactions, RedactionsMut};

use super::{EditError, EditSession, LayerContentPolicy};
use pdfcer_attach::doc_metadata::{
    MetadataInventory, MetadataItemId, MetadataRemoval, MetadataRemoveOptions, Target,
};
use pdfcer_attach::verbs::metadata_remove::{MetadataRemoveHost, remove_metadata};
use pdfcer_attach::verbs::purge_attachment;

impl MetadataRemoveHost for EditSession {
    fn remove_by_verb(&mut self, target: &Target, notes: &mut Vec<String>) -> Result<(), String> {
        let text = |e: EditError| e.to_string();
        match target {
            Target::Comment(id) => self
                .annotations_mut()
                .delete_annotation(*id)
                .map(drop)
                .map_err(text),
            Target::Attachment(key) => purge_attachment(self, key).map_err(|e| text(e.into())),
            Target::Layer(id) => self
                .layers_mut()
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
    /// [`doc_metadata::metadata_inventory`](pdfcer_attach::doc_metadata::metadata_inventory).
    /// The earlier-revisions item reflects the file as opened.
    #[must_use]
    pub fn metadata_inventory(self) -> MetadataInventory {
        let this = self.session;
        pdfcer_attach::doc_metadata::metadata_inventory(&this.view(), this.core.base.bytes())
    }
}

impl RedactionsMut<'_> {
    /// Remove the items `ids` names, taken from
    /// [`Redactions::metadata_inventory`]. One undo entry.
    ///
    /// - Comments, attachments, hidden layers (with their content) and form
    ///   data go through [`annotations_mut().delete_annotation`](crate::edit::EditSession::annotations_mut), [`attachments_mut().detach_file`](crate::edit::EditSession::attachments_mut),
    ///   [`LayersMut::delete_layer`](pdfcer_layers::LayersMut::delete_layer) and `forms_mut().reset_form`; form data resets
    ///   to each field's `/DV` (§12.7.5.3), skipping signatures and
    ///   read-only fields, which is disclosed. An attachment's data goes even
    ///   when a page or another object still uses the file, which
    ///   `detach_file` on its own keeps.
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
    /// # use pdfcer_attach::doc_metadata::MetadataRemoveOptions;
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
        Ok(remove_metadata(&mut *self.session, ids, options)?)
    }
}
