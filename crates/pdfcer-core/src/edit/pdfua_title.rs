//! The PDF/UA fixups that write document-level metadata: showing the title
//! (ISO 14289-1 §7.1 ¶10, ISO 14289-2 §8.11.2), the XMP `dc:title` it shows
//! (ISO 14289-1 §7.1 ¶8), and the `pdfuaid` identification (ISO 14289-1 §5,
//! ISO 14289-2 §5).

use super::{CommandKind, EditError, EditSession, InfoField, PermissionBit};
use crate::object::{Dict, ObjId};
use crate::page_tree::PageTreeError;
use crate::preflight::{PdfuaPart, PdfuaReport};
use pdfcer_metadata::xmp_rewrite::Policy;
use pdfcer_preflight::verbs::ua_title::{self, Source, TitleFault, TitleHost};

/// Where the title [`EditSession::set_display_doc_title`] shows came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DocTitleSource {
    /// The XMP metadata already had a `dc:title`.
    Existing,
    /// The caller supplied it; it was written to `/Info /Title` and to
    /// `dc:title`.
    Supplied,
    /// The document's `/Info /Title`, copied into `dc:title`.
    CopiedFromInfo,
}

/// What [`EditSession::set_display_doc_title`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DocTitleOutcome {
    /// Whether anything was written (one undo entry when true).
    pub changed: bool,
    /// Where the title came from.
    pub source: DocTitleSource,
    /// Whether a new XMP metadata stream was created to hold `dc:title`.
    pub packet_created: bool,
}

impl EditSession {
    /// Make viewers show the document's title rather than its file name:
    /// `/ViewerPreferences /DisplayDocTitle true` (ISO 14289-1 §7.1 ¶10,
    /// ISO 14289-2 §8.11.2; Matterhorn 07-001/07-002), with the title it
    /// shows in the XMP `dc:title` (ISO 14289-1 §7.1 ¶8, Matterhorn 06-003).
    ///
    /// The title, in order: `title` when given (written to `/Info /Title`
    /// and `dc:title`); the packet's existing `dc:title`; the `/Info /Title`,
    /// copied into `dc:title`. With none of them the call is refused: pdfcer
    /// never invents a title. A document with no XMP packet gets a minimal
    /// one when a title has to be written into it. One undo step.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentTitleMissing`] when there is no title;
    /// [`EditError::XmpPacketUnwritable`] when the packet cannot be updated;
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`] when a packet
    /// would have to be created; the encryption and certification refusals.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_core::document::Document;
    /// use pdfcer_core::edit::{DocTitleSource, EditError, EditSession};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let doc = Document::from_bytes(
    ///     include_bytes!("../../../../fixtures/synthetic/hello.pdf").to_vec(),
    /// )?;
    /// let mut session = EditSession::new(doc);
    /// let outcome = session.set_display_doc_title(Some("Quarterly report"))?;
    /// assert_eq!(outcome.source, DocTitleSource::Supplied);
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_display_doc_title(
        &mut self,
        title: Option<&str>,
    ) -> Result<DocTitleOutcome, EditError> {
        let done = ua_title::set_display_doc_title(self, title)?;
        Ok(DocTitleOutcome {
            changed: done.changed,
            source: match done.source {
                Source::Existing => DocTitleSource::Existing,
                Source::Supplied => DocTitleSource::Supplied,
                Source::CopiedFromInfo => DocTitleSource::CopiedFromInfo,
            },
            packet_created: done.packet_created,
        })
    }

    /// Claim PDF/UA conformance in the XMP metadata: `pdfuaid:part` (and,
    /// for PDF/UA-2, `pdfuaid:rev` `2024`), ISO 14289-1 §5 / ISO 14289-2 §5.
    ///
    /// The claim is written only when [`Self::validate_pdfua`] finds nothing
    /// failing but the identification itself (and, for PDF/UA-2, the file
    /// is PDF 2.0); anything else withholds it, so pdfcer never claims
    /// conformance for a file its checks show does not conform. Passing is
    /// not a full conformance verdict: the needs-a-person findings and the
    /// report's `not_checked` requirements still stand. Returns whether anything was written (one undo
    /// step).
    ///
    /// # Errors
    ///
    /// [`EditError::PdfuaIdentificationWithheld`] listing each failing
    /// finding; [`EditError::XmpPacketUnwritable`]; the encryption and
    /// certification refusals.
    pub fn write_pdfua_identification(&mut self, part: PdfuaPart) -> Result<bool, EditError> {
        ua_title::write_pdfua_identification(self, part)
    }

    /// [`validate_pdfua`](crate::preflight::validate_pdfua) on the session as it stands. The header row
    /// (veraPDF 6.1-1) reads file bytes, which an edited session has none
    /// of; a save keeps the opened file's header, so that row is answered
    /// from the opened file.
    #[must_use]
    pub fn validate_pdfua(&self, part: PdfuaPart) -> PdfuaReport {
        ua_title::validate(&self.core, part)
    }

    /// The gate every catalog-level PDF/UA fixup passes.
    pub(super) fn check_metadata_edit(&self) -> Result<(), EditError> {
        if crate::encryption_gate::forbids(&self.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.check_certification()?;
        Ok(())
    }

    /// The catalog's id and a copy of its dictionary.
    pub(super) fn catalog_entry(&self) -> Result<(ObjId, Dict), EditError> {
        Ok(ua_title::catalog_entry(&self.core)?)
    }
}

impl From<TitleFault> for EditError {
    fn from(fault: TitleFault) -> Self {
        match fault {
            TitleFault::DocumentTitleMissing => Self::DocumentTitleMissing,
            TitleFault::PdfuaIdentificationWithheld { part, reasons } => {
                Self::PdfuaIdentificationWithheld { part, reasons }
            }
            TitleFault::XmpPacketUnwritable { reason } => Self::XmpPacketUnwritable { reason },
            TitleFault::ObjectCreationWouldExposeHiddenObjects { count } => {
                Self::ObjectCreationWouldExposeHiddenObjects { count }
            }
            TitleFault::NoPageTreeRoot => Self::PageTree(PageTreeError::NoPageTreeRoot),
            TitleFault::NotADictionary { id, key } => Self::NotADictionary { id, key },
            TitleFault::ObjectNumbersExhausted => Self::ObjectNumbersExhausted,
        }
    }
}

impl TitleHost for EditSession {
    type Error = EditError;

    fn check_metadata_edit(&self) -> Result<(), EditError> {
        EditSession::check_metadata_edit(self)
    }
    fn info_title(&self) -> Option<String> {
        self.info_text(InfoField::Title).map(|t| t.text)
    }
    fn set_info_title(&mut self, title: &str) -> Result<(), EditError> {
        self.set_info_field(InfoField::Title, Some(title))
            .map(|_| ())
    }
    fn xmp_policy(&self) -> Policy {
        Policy {
            languages: self.xmp_sync.languages,
            authors: self.xmp_sync.authors,
        }
    }
    fn grouped<R>(&mut self, kind: CommandKind, f: impl FnOnce(&mut Self) -> R) -> R {
        EditSession::grouped(self, kind, f)
    }
    fn undo_top_serial(&self) -> u64 {
        EditSession::undo_top_serial(self)
    }
}
