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
use pdfcer_preflight::verbs::pdfx_convert::PdfxHost;

impl EditSession {
    /// Moved: [`PreflightMut::convert_to_pdfx`](crate::edit::PreflightMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.preflight_mut().convert_to_pdfx(..); forwarder: gui"
    )]
    pub fn convert_to_pdfx(
        &mut self,
        level: PdfxLevel,
        conversion: &PdfxConversion,
        flattener: &dyn TransparencyFlattener,
        converter: &dyn ColourConverter,
    ) -> Result<PdfxConversionReport, EditError> {
        self.preflight_mut()
            .convert_to_pdfx(level, conversion, flattener, converter)
    }
}

impl PdfxHost for EditSession {
    fn spot_to_process(&mut self, selection: &InkSelection) -> Result<InkEditReport, EditError> {
        self.output_mut().spot_to_process(selection)
    }
    fn convert_colours(
        &mut self,
        scope: &ConvertScope,
        conversion: &ColourConversion,
        converter: &dyn ColourConverter,
    ) -> Result<ConvertColoursReport, EditError> {
        self.output_mut()
            .convert_colours(scope, conversion, converter)
    }
    fn pages(&self) -> Result<Vec<Page>, EditError> {
        Ok(EditSession::pages(self)?)
    }
    fn set_page_boxes(&mut self, edits: &[PageBoxEdit]) -> Result<(), EditError> {
        self.page_ops_mut().set_page_boxes(edits).map(|_| ())
    }
}
