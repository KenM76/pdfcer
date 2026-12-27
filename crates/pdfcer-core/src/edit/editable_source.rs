//! The session as an [`EditableSource`], and compiling a hand-edited export
//! back into it ([`EditSession::import_editable`]).

use super::{EditError, EditSession};
use pdfcer_model::PdfVersion;
use pdfcer_model::document::Document;
use pdfcer_model::editable::sealed::Sealed;
use pdfcer_model::editable::{EditableSource, ImportReport};
use pdfcer_model::object::{ObjId, Object, Stream};
use pdfcer_model::view::StreamSource;
use std::collections::BTreeSet;

impl Sealed for EditSession {}

impl EditableSource for EditSession {
    fn object_ids(&self) -> Vec<ObjId> {
        let ids: BTreeSet<(u32, u16)> = self
            .core
            .base
            .objects()
            .map(|o| o.id)
            .chain(self.core.state.keys().copied())
            .filter(|id| !self.core.deleted.contains(id))
            .map(|id| (id.num, id.generation))
            .collect();
        ids.into_iter().map(|(n, g)| ObjId::new(n, g)).collect()
    }

    fn object(&self, id: ObjId) -> Option<&Object> {
        self.value(id)
    }

    fn stream_bytes(&self, stream: &Stream) -> Option<&[u8]> {
        StreamSource::Split {
            base: self.core.base.bytes(),
            staged: &self.core.staging,
        }
        .slice(stream.data_span)
    }

    fn pdf_version(&self) -> PdfVersion {
        self.core.base.version()
    }

    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        self.core.trailer.get(key)
    }

    fn is_encrypted(&self) -> bool {
        self.core.base.encryption().is_some()
    }
}

impl EditSession {
    /// Compile a hand-edited [`pdfcer_model::editable::export`] of this session back
    /// into it, as one undo entry (`CommandKind::ImportEditable`).
    ///
    /// The diff is [`pdfcer_model::editable::import`]'s, taken against the session's
    /// current state rather than its base: objects that changed are replaced,
    /// objects the export added are created under their exported numbers, and
    /// objects it dropped are deleted. Nothing is written to disk; Save
    /// commits it like any other edit, as an incremental update by default.
    ///
    /// [`ImportReport::base`] says whether `edited` was exported from the
    /// session's current state. The edit is applied either way; refusing a
    /// [`pdfcer_model::editable::ExportBase::Differs`] import is the caller's choice
    /// to make before calling.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`] when the document's permissions forbid
    /// modifying contents, and the certification refusal.
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession};
    /// # use pdfcer_model::document::Document;
    /// # use pdfcer_model::editable;
    /// # fn demo(doc: Document) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(doc);
    /// let exported = editable::export(&session)?;
    /// // ... the operator edits `exported` in a text editor ...
    /// let edited = Document::from_bytes(exported)?;
    /// let report = session.import_editable(&edited)?;
    /// assert!(report.is_empty());
    /// # Ok(())
    /// # }
    /// ```
    pub fn import_editable(&mut self, edited: &Document) -> Result<ImportReport, EditError> {
        crate::edit::pdfua_title::check_content_edit(self)?;
        Ok(pdfcer_session::import_editable::import_editable(
            self, edited,
        ))
    }
}
