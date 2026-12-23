//! PDF/UA fixups: the language and tab-order verbs, and [`EditSession::fix_pdfua`],
//! which runs every fixup in order and re-validates (ISO 14289-1, ISO 14289-2).

use super::{Command, CommandKind, EditError, EditSession, ObjectWrite, PageTabs};
use crate::object::{Name, Object};
use crate::preflight::{PdfuaPart, PdfuaReport, lang_well_formed};
use crate::textstring::{decode_text_string, encode_text_string};
use pdfcer_preflight::verbs::pdfua_fix::{self as pdfua, ArtifactSummary, PdfuaFixHost};
use pdfcer_preflight::verbs::ua_title::{self, TitleOutcome};

pub use pdfcer_preflight::{
    FixPdfuaOptions, FixPdfuaReport, PdfuaFixup, PdfuaFixupOutcome, PdfuaFixupResult,
};

impl EditSession {
    /// Set the catalog's `/Lang`, the document's default natural language
    /// (ISO 32000-1 §14.9.2.1; ISO 14289-1 §7.2 ¶3, ISO 14289-2 §8.4.4).
    /// `tag` is a BCP 47 tag such as `en-US`, checked for shape only.
    /// Returns whether anything was written (one undo step).
    ///
    /// # Errors
    ///
    /// [`EditError::LanguageTagMalformed`]; the encryption and
    /// certification refusals.
    pub fn set_document_language(&mut self, tag: &str) -> Result<bool, EditError> {
        self.check_metadata_edit()?;
        let tag = tag.trim();
        if !lang_well_formed(tag) {
            return Err(EditError::LanguageTagMalformed {
                tag: tag.to_owned(),
            });
        }
        let (id, mut catalog) = self.catalog_entry()?;
        if self.document_language().as_deref() == Some(tag) {
            return Ok(false);
        }
        catalog.insert(Name::from(b"Lang"), Object::String(encode_text_string(tag)));
        self.commit(Command {
            kind: CommandKind::SetDocumentLanguage,
            objects: vec![ObjectWrite {
                id,
                before: self.core.state.get(&id).cloned(),
                after: Some(Object::Dict(catalog)),
            }],
            removals: Vec::new(),
            trailer: None,
        });
        Ok(true)
    }

    /// The catalog's `/Lang`, decoded, when it is a string.
    #[must_use]
    pub fn document_language(&self) -> Option<String> {
        let (_, catalog) = self.catalog_entry().ok()?;
        let value = match catalog.get(b"Lang")? {
            Object::Reference(id) => self.value(*id)?,
            direct => direct,
        };
        match value {
            Object::String(bytes) => Some(decode_text_string(bytes).text),
            _ => None,
        }
    }

    /// Give every page with annotations a tab order PDF/UA permits:
    /// `/Tabs /S` (ISO 14289-1 §7.18.3; ISO 14289-2 §8.9.3.3 also permits
    /// `/A` and `/W`, which are kept). Returns the 0-based pages changed
    /// (one undo step).
    ///
    /// # Errors
    ///
    /// The encryption and certification refusals; page-tree errors.
    pub fn set_pdfua_tab_order(&mut self, part: PdfuaPart) -> Result<Vec<usize>, EditError> {
        self.check_metadata_edit()?;
        let permitted: &[PageTabs] = match part {
            PdfuaPart::Ua1 => &[PageTabs::Structure],
            PdfuaPart::Ua2 => &[
                PageTabs::Structure,
                PageTabs::ArrayOrder,
                PageTabs::WidgetOrder,
            ],
        };
        let mut wrong = Vec::new();
        for (index, slot) in self.page_slots()?.iter().enumerate() {
            let Some(Object::Dict(page)) = self.value(slot.id) else {
                continue;
            };
            let tabs = PageTabs::from_entry(page.get(b"Tabs"));
            if pdfcer_pageops::verbs::page_has_annotations(&self.core, page)
                && !permitted.contains(&tabs)
            {
                wrong.push(index);
            }
        }
        self.grouped(CommandKind::SetPdfuaTabOrder, |s| {
            wrong.iter().try_for_each(|&i| {
                s.page_ops_mut()
                    .set_page_tabs(i, PageTabs::Structure)
                    .map(|_| ())
            })
        })?;
        Ok(wrong)
    }

    /// Run every PDF/UA fixup in order, as one undo step, then re-validate:
    /// language, title, tab order, artifacts, identification. A fixup that
    /// is refused or skipped is recorded and the rest still run; the
    /// identification is written only when nothing else fails (see
    /// [`Self::write_pdfua_identification`]).
    ///
    /// # Errors
    ///
    /// Only the encryption and certification refusals; every fixup's own
    /// refusal lands in the report.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_core::document::Document;
    /// use pdfcer_core::edit::{EditSession, FixPdfuaOptions};
    /// use pdfcer_core::preflight::PdfuaPart;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let doc = Document::from_bytes(
    ///     include_bytes!("../../../../fixtures/synthetic/hello.pdf").to_vec(),
    /// )?;
    /// let mut session = EditSession::new(doc);
    /// let options = FixPdfuaOptions::default().with_lang("en-US");
    /// let report = session.fix_pdfua(PdfuaPart::Ua1, &options)?;
    /// // An untagged file is not made conformant, so no claim is written.
    /// assert!(!report.identified());
    /// # Ok(())
    /// # }
    /// ```
    pub fn fix_pdfua(
        &mut self,
        part: PdfuaPart,
        options: &FixPdfuaOptions,
    ) -> Result<FixPdfuaReport, EditError> {
        pdfua::fix_pdfua(self, part, options)
    }
}

impl PdfuaFixHost for EditSession {
    type Error = EditError;

    fn check_metadata_edit(&self) -> Result<(), EditError> {
        EditSession::check_metadata_edit(self)
    }
    fn set_document_language(&mut self, tag: &str) -> Result<bool, EditError> {
        EditSession::set_document_language(self, tag)
    }
    fn document_language(&self) -> Option<String> {
        EditSession::document_language(self)
    }
    fn set_pdfua_tab_order(&mut self, part: PdfuaPart) -> Result<Vec<usize>, EditError> {
        EditSession::set_pdfua_tab_order(self, part)
    }
    fn set_display_doc_title(&mut self, title: Option<&str>) -> Result<TitleOutcome, EditError> {
        Ok(ua_title::set_display_doc_title(self, title)?)
    }
    fn mark_untagged_as_artifacts(&mut self) -> Result<ArtifactSummary, EditError> {
        let report = EditSession::mark_untagged_as_artifacts(self, &[])?;
        let mut summary = ArtifactSummary::default();
        summary.sequences = report.sequences;
        summary.items = report.items;
        summary.pages_marked = report.marked.len();
        summary.skipped = report.skipped;
        summary.disclosures = report.disclosures;
        Ok(summary)
    }
    fn write_pdfua_identification(&mut self, part: PdfuaPart) -> Result<bool, EditError> {
        EditSession::write_pdfua_identification(self, part)
    }
    fn validate_pdfua(&self, part: PdfuaPart) -> PdfuaReport {
        EditSession::validate_pdfua(self, part)
    }
}

#[cfg(test)]
#[path = "pdfua_fix_tests.rs"]
mod tests;
