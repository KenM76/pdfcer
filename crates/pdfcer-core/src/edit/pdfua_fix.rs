//! PDF/UA fixups: the language and tab-order verbs, and [`EditSession::fix_pdfua`],
//! which runs every fixup in order and re-validates (ISO 14289-1, ISO 14289-2).

use super::{Command, CommandKind, EditError, EditSession, ObjectWrite, PageTabs};
use crate::object::{Name, Object};
use crate::preflight::{PdfuaPart, lang_well_formed};
use crate::textstring::{decode_text_string, encode_text_string};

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
        self.check_metadata_edit()?;
        let mut results = Vec::new();
        let mut disclosures = Vec::new();
        self.grouped(CommandKind::FixPdfua, |s| {
            results.push(s.fixup_language(options.lang.as_deref()));
            results.push(s.fixup_title(options.title.as_deref(), &mut disclosures));
            results.push(s.fixup_tabs(part));
            results.push(s.fixup_artifacts(&mut disclosures));
            results.push(s.fixup_identification(part));
        });
        Ok(FixPdfuaReport::new(
            results,
            disclosures,
            self.validate_pdfua(part),
        ))
    }

    /// Run one PDF/UA fixup as [`Self::fix_pdfua`] runs it, for
    /// [`Self::apply_fixup`]; disclosures are appended to `out`.
    pub(super) fn run_pdfua_step(
        &mut self,
        step: PdfuaFixup,
        part: PdfuaPart,
        options: &FixPdfuaOptions,
        out: &mut Vec<String>,
    ) -> PdfuaFixupResult {
        match step {
            PdfuaFixup::Language => self.fixup_language(options.lang.as_deref()),
            PdfuaFixup::DisplayDocTitle => self.fixup_title(options.title.as_deref(), out),
            PdfuaFixup::TabOrder => self.fixup_tabs(part),
            PdfuaFixup::Artifacts => self.fixup_artifacts(out),
            PdfuaFixup::Identification => self.fixup_identification(part),
            // `PdfuaFixup` is non-exhaustive across the crate boundary.
            _ => result(
                step,
                PdfuaFixupOutcome::Refused,
                "This build does not know this fixup.".to_owned(),
            ),
        }
    }

    fn fixup_language(&mut self, lang: Option<&str>) -> PdfuaFixupResult {
        let fixup = PdfuaFixup::Language;
        let Some(tag) = lang else {
            return match self.document_language() {
                Some(l) if lang_well_formed(&l) => result(
                    fixup,
                    PdfuaFixupOutcome::AlreadyDone,
                    format!("/Lang is {l}."),
                ),
                _ => result(
                    fixup,
                    PdfuaFixupOutcome::Skipped,
                    "No language was given and the document states none; pdfcer does not \
                     guess a language."
                        .to_owned(),
                ),
            };
        };
        match self.set_document_language(tag) {
            Ok(true) => result(
                fixup,
                PdfuaFixupOutcome::Applied,
                format!("Set /Lang to {tag}."),
            ),
            Ok(false) => result(
                fixup,
                PdfuaFixupOutcome::AlreadyDone,
                format!("/Lang is {tag}."),
            ),
            Err(e) => refused(fixup, &e),
        }
    }

    fn fixup_title(&mut self, title: Option<&str>, out: &mut Vec<String>) -> PdfuaFixupResult {
        use super::DocTitleSource as Src;
        let fixup = PdfuaFixup::DisplayDocTitle;
        let outcome = match self.set_display_doc_title(title) {
            Ok(o) => o,
            Err(e) => return refused(fixup, &e),
        };
        if outcome.source == Src::CopiedFromInfo && outcome.changed {
            out.push("Copied the /Info /Title into the XMP dc:title.".to_owned());
        }
        if outcome.packet_created {
            out.push("Created an XMP metadata stream to hold dc:title.".to_owned());
        }
        if outcome.changed {
            let detail = "Set /DisplayDocTitle true and the title it shows.";
            result(fixup, PdfuaFixupOutcome::Applied, detail.to_owned())
        } else {
            let detail = "/DisplayDocTitle is true and dc:title is present.";
            result(fixup, PdfuaFixupOutcome::AlreadyDone, detail.to_owned())
        }
    }

    fn fixup_tabs(&mut self, part: PdfuaPart) -> PdfuaFixupResult {
        let fixup = PdfuaFixup::TabOrder;
        match self.set_pdfua_tab_order(part) {
            Ok(pages) if pages.is_empty() => {
                let detail = "Every page with annotations has a permitted tab order.";
                result(fixup, PdfuaFixupOutcome::AlreadyDone, detail.to_owned())
            }
            Ok(pages) => {
                let list: Vec<String> = pages.iter().map(|p| (p + 1).to_string()).collect();
                let detail = format!("Set /Tabs /S on page(s) {}.", list.join(", "));
                result(fixup, PdfuaFixupOutcome::Applied, detail)
            }
            Err(e) => refused(fixup, &e),
        }
    }

    fn fixup_artifacts(&mut self, out: &mut Vec<String>) -> PdfuaFixupResult {
        let fixup = PdfuaFixup::Artifacts;
        let report = match self.mark_untagged_as_artifacts(&[]) {
            Ok(r) => r,
            Err(e) => return refused(fixup, &e),
        };
        out.extend(report.disclosures);
        for (page, why) in &report.skipped {
            out.push(format!("Page {}: not marked: {why}.", page + 1));
        }
        if report.sequences == 0 {
            let detail = "No untagged content was found that could be marked.";
            return result(fixup, PdfuaFixupOutcome::AlreadyDone, detail.to_owned());
        }
        let detail = format!(
            "Marked {} item(s) on {} page(s) as artifacts.",
            report.items,
            report.marked.len()
        );
        result(fixup, PdfuaFixupOutcome::Applied, detail)
    }

    fn fixup_identification(&mut self, part: PdfuaPart) -> PdfuaFixupResult {
        let fixup = PdfuaFixup::Identification;
        let n = part.number();
        match self.write_pdfua_identification(part) {
            Ok(true) => {
                let detail = format!("Wrote the PDF/UA-{n} identification.");
                result(fixup, PdfuaFixupOutcome::Applied, detail)
            }
            Ok(false) => {
                let detail = format!("The PDF/UA-{n} identification is present.");
                result(fixup, PdfuaFixupOutcome::AlreadyDone, detail)
            }
            Err(e) => refused(fixup, &e),
        }
    }
}

fn result(fixup: PdfuaFixup, outcome: PdfuaFixupOutcome, detail: String) -> PdfuaFixupResult {
    PdfuaFixupResult::new(fixup, outcome, detail)
}

fn refused(fixup: PdfuaFixup, e: &EditError) -> PdfuaFixupResult {
    result(fixup, PdfuaFixupOutcome::Refused, e.to_string())
}

#[cfg(test)]
#[path = "pdfua_fix_tests.rs"]
mod tests;
