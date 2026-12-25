//! Convert a document to a PDF/X level: the shipped prepress verbs run in
//! order, the claim is written, and the result is validated before the
//! claim is allowed to stay.

use super::{EditError, EditSession, PageBoxEdit};
use crate::preflight::PdfxLevel;
#[cfg(doc)]
use crate::preflight::validate_pdfx;
use crate::prepress::{
    ColourConversion, ColourConverter, ConvertColoursReport, ConvertScope, InkEditReport,
    InkSelection, PdfxConversion, PdfxConversionReport,
};
use pdfcer_model::page_tree::Page;
use pdfcer_preflight::transparency::TransparencyFlattener;
use pdfcer_preflight::verbs::pdfx_convert::{self as pdfx, PdfxHost};

impl EditSession {
    /// Convert the document to PDF/X `level` for `conversion`'s printing
    /// condition, and write the claim only when the result passes
    /// [`validate_pdfx`]. One undo entry.
    ///
    /// The steps, each reported in [`PdfxConversionReport::steps`]:
    ///
    /// 1. X-1a and X-3 forbid transparency (ISO 15930-4 §6.13, -6 §6.13):
    ///    every page's content is flattened through `flattener`
    ///    ([`Self::flatten_transparency`]). Annotations using transparency
    ///    are left and disclosed. X-4 keeps transparency.
    /// 2. [`PdfxConversion::spot_to_process`], when set
    ///    ([`Self::spot_to_process`]).
    /// 3. Colours move to the intent's profile through `converter`
    ///    ([`Self::convert_colours`]; pdfcer-core does no colour
    ///    arithmetic, decision 064). X-1a converts `DeviceRGB`, ICC RGB,
    ///    `CalRGB` and `Lab`, and grey too when `CalGray` or ICC grey is
    ///    drawn (ISO 15930-4 §6.2.4); X-3 and X-4 convert `DeviceRGB` only,
    ///    since their colour-managed spaces are allowed. The profile becomes
    ///    the one `/GTS_PDFX` output intent (ISO 32000-2 §14.11.5, Table
    ///    365), with [`crate::prepress::PdfxOutputIntent`]'s condition
    ///    entries; any further `/GTS_PDFX` intent is removed.
    /// 4. Pages with neither a `/TrimBox` nor an `/ArtBox` get a `/TrimBox`
    ///    equal to the crop box, the value Table 30 already defaults it to;
    ///    disclosed as inferred. A page whose written `/BleedBox` does not
    ///    contain its crop box is left and disclosed. `/BleedBox` is never
    ///    written: it defaults to the crop box (§14.11.2).
    /// 5. The claim: Info `GTS_PDFXVersion` (and `GTS_PDFXConformance`
    ///    `PDF/X-1a:2001` for that level), `/Trapped`, `/Title`,
    ///    `/CreationDate` and `/ModDate` as asked; the XMP packet's
    ///    `pdfxid:GTS_PDFXVersion` with `pdfx:` and `pdf:Trapped` mirrors,
    ///    a packet created for X-4, which requires one (spec RAG
    ///    `pdfx__ref__file_identification.md`).
    ///
    /// Then the document is validated. On [`crate::preflight::PdfxVerdict::Fails`] (or
    /// anything but `Conforms` with [`PdfxConversion::require_conforms`])
    /// the claim is taken back and, unless [`PdfxConversion::keep_partial`],
    /// every step too: the document is as it was, and
    /// [`PdfxConversionReport::validation`] lists what remains. A claim is
    /// never left on a file that fails. On `Unconfirmed` the claim stays
    /// and the report says which rows pdfcer could not check.
    ///
    /// # Errors
    ///
    /// Any error of the verbs it runs, after which nothing is changed:
    /// [`EditError::DocumentEncrypted`] and the certification gate,
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    /// [`EditError::FlattenPpiOutOfRange`],
    /// [`EditError::TransparencyFlattenFailed`],
    /// [`EditError::ColourConversionRefused`] (an unusable profile).
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # fn demo(
    /// #     session: &mut pdfcer_core::edit::EditSession,
    /// #     flattener: &dyn pdfcer_preflight::transparency::TransparencyFlattener,
    /// #     converter: &dyn pdfcer_core::prepress::ColourConverter,
    /// #     profile: Vec<u8>,
    /// # ) -> Result<(), pdfcer_core::edit::EditError> {
    /// use pdfcer_core::preflight::PdfxLevel;
    /// use pdfcer_core::prepress::{PdfxConversion, PdfxOutputIntent};
    ///
    /// let intent = PdfxOutputIntent::new(profile).with_condition("FOGRA39");
    /// let conversion = PdfxConversion::new(intent).with_title("Brochure");
    /// let report = session.convert_to_pdfx(PdfxLevel::X4, &conversion, flattener, converter)?;
    /// if !report.claimed {
    ///     for f in &report.validation.preflight.findings {
    ///         println!("{}: {}", f.rule_id, f.message);
    ///     }
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn convert_to_pdfx(
        &mut self,
        level: PdfxLevel,
        conversion: &PdfxConversion,
        flattener: &dyn TransparencyFlattener,
        converter: &dyn ColourConverter,
    ) -> Result<PdfxConversionReport, EditError> {
        pdfx::convert_to_pdfx(self, level, conversion, flattener, converter)
    }
}

impl PdfxHost for EditSession {
    fn spot_to_process(&mut self, selection: &InkSelection) -> Result<InkEditReport, EditError> {
        EditSession::spot_to_process(self, selection)
    }
    fn convert_colours(
        &mut self,
        scope: &ConvertScope,
        conversion: &ColourConversion,
        converter: &dyn ColourConverter,
    ) -> Result<ConvertColoursReport, EditError> {
        EditSession::convert_colours(self, scope, conversion, converter)
    }
    fn pages(&self) -> Result<Vec<Page>, EditError> {
        Ok(EditSession::pages(self)?)
    }
    fn set_page_boxes(&mut self, edits: &[PageBoxEdit]) -> Result<(), EditError> {
        self.page_ops_mut().set_page_boxes(edits).map(|_| ())
    }
}
