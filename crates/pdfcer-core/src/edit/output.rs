//! The output handles of an [`EditSession`]: `session.output()` and
//! `session.output_mut()` hold the verbs that shape what a save writes:
//! encryption and permissions, and the PDF/UA identification and language
//! setters.
//!
//! The verbs sit beside the code they drive, in `encryption.rs`,
//! `pdfua_fix.rs` and `pdfua_title.rs`.

use super::*;
use crate::preflight::PdfuaPart;

/// Output verbs of an [`EditSession`] that leave it unchanged; from
/// [`EditSession::output`].
#[derive(Debug, Clone, Copy)]
pub struct Output<'a> {
    pub(super) session: &'a EditSession,
}

/// Output verbs of an [`EditSession`] that change it or its document; from
/// [`EditSession::output_mut`].
#[derive(Debug)]
pub struct OutputMut<'a> {
    pub(super) session: &'a mut EditSession,
}

impl EditSession {
    /// The output verbs that do not change this session.
    pub const fn output(&self) -> Output<'_> {
        Output { session: self }
    }

    /// The output verbs that change this session or its document.
    pub const fn output_mut(&mut self) -> OutputMut<'_> {
        OutputMut { session: self }
    }
}

impl<'a> Output<'a> {
    /// The read-only optimize verbs.
    #[must_use]
    pub const fn optimize(self) -> OptimizeView<'a> {
        OptimizeView::new(self.session)
    }
}

impl<'a> OutputMut<'a> {
    /// The PDF/A conversion verbs.
    pub const fn pdfa(self) -> PdfaMut<'a> {
        PdfaMut::new(self.session)
    }

    /// The mutating optimize verbs.
    pub const fn optimize(self) -> OptimizeMut<'a> {
        OptimizeMut::new(self.session)
    }
}

impl EditSession {
    /// Deprecated: use `session.output().set_encryption(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.output().set_encryption(..); forwarder: gui"
    )]
    pub fn set_encryption(
        &self,
        settings: &EncryptionSettings,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        self.output().set_encryption(settings, options)
    }

    /// Deprecated: use `session.output_mut().set_permissions(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().set_permissions(..); forwarder: gui"
    )]
    pub fn set_permissions(
        &mut self,
        settings: &EncryptionSettings,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        self.output_mut().set_permissions(settings, options)
    }

    /// Deprecated: use `session.output_mut().remove_encryption(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().remove_encryption(..); forwarder: gui"
    )]
    pub fn remove_encryption(
        &mut self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), EncryptError> {
        self.output_mut().remove_encryption(options)
    }
    /// Deprecated: use `session.output_mut().set_document_language(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().set_document_language(..); forwarder: engine"
    )]
    pub fn set_document_language(&mut self, tag: &str) -> Result<bool, EditError> {
        self.output_mut().set_document_language(tag)
    }

    /// Deprecated: use `session.output_mut().set_pdfua_tab_order(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().set_pdfua_tab_order(..); forwarder: engine"
    )]
    pub fn set_pdfua_tab_order(&mut self, part: PdfuaPart) -> Result<Vec<usize>, EditError> {
        self.output_mut().set_pdfua_tab_order(part)
    }
    /// Deprecated: use `session.output_mut().set_display_doc_title(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().set_display_doc_title(..); forwarder: engine"
    )]
    pub fn set_display_doc_title(
        &mut self,
        title: Option<&str>,
    ) -> Result<DocTitleOutcome, EditError> {
        self.output_mut().set_display_doc_title(title)
    }

    /// Deprecated: use `session.output_mut().write_pdfua_identification(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().write_pdfua_identification(..); forwarder: engine"
    )]
    pub fn write_pdfua_identification(&mut self, part: PdfuaPart) -> Result<bool, EditError> {
        self.output_mut().write_pdfua_identification(part)
    }
}
