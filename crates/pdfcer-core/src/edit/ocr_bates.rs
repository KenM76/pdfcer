//! The OCR text layer and Bates numbering verbs.

use super::*;

impl EditSession {
    /// Deprecated: use `session.text_mut().add_ocr_layer(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.text_mut().add_ocr_layer(..); forwarder: gui"
    )]
    pub fn add_ocr_layer(
        &mut self,
        pages: &[OcrPageLayer<'_>],
        opts: &pdfcer_ocr::layer::OcrLayerOptions,
    ) -> Result<Vec<pdfcer_ocr::layer::OcrLayerReport>, pdfcer_ocr::layer::OcrLayerError> {
        self.text_mut().add_ocr_layer(pages, opts)
    }

    /// Deprecated: use `session.text().find_ocr_layers()`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.text().find_ocr_layers(); forwarder: gui"
    )]
    pub fn find_ocr_layers(
        &self,
    ) -> Result<Vec<pdfcer_ocr::marker::OcrLayerRef>, pdfcer_model::page_tree::PageTreeError> {
        self.text().find_ocr_layers()
    }

    /// Deprecated: use `session.text_mut().remove_ocr_layer(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.text_mut().remove_ocr_layer(..); forwarder: gui"
    )]
    pub fn remove_ocr_layer(
        &mut self,
        layer: &pdfcer_ocr::marker::OcrLayerRef,
    ) -> Result<pdfcer_ocr::layer::OcrLayerRemoval, pdfcer_ocr::layer::OcrLayerError> {
        self.text_mut().remove_ocr_layer(layer)
    }

    /// Deprecated: use `session.page_ops_mut().stamp_bates(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.page_ops_mut().stamp_bates(..); forwarder: gui"
    )]
    pub fn stamp_bates(
        &mut self,
        stamp: &pdfcer_pagemarks::bates::BatesStamp,
        first: u64,
    ) -> Result<pdfcer_pagemarks::bates::BatesOutcome, EditError> {
        self.page_ops_mut().stamp_bates(stamp, first)
    }

    /// Deprecated: use `session.page_ops_mut().remove_bates(..)`.
    #[deprecated(
        since = "0.202.0",
        note = "use session.page_ops_mut().remove_bates(..); forwarder: gui"
    )]
    pub fn remove_bates(
        &mut self,
        pages: Option<&[usize]>,
    ) -> Result<pdfcer_pagemarks::bates::BatesRemoval, EditError> {
        self.page_ops_mut().remove_bates(pages)
    }
}
