//! The invisible OCR text layer verbs (ISO 32000-1 §9.3.6 Table 106,
//! rendering mode 3) on the text handles.

use pdfcer_model::page_tree::PageTreeError;
use pdfcer_ocr::layer::{
    OcrLayerError, OcrLayerOptions, OcrLayerRemoval, OcrLayerReport, OcrPageLayer,
};
use pdfcer_ocr::marker::OcrLayerRef;

use super::super::TextEdits;
use super::{TextEditsMut, TextMutHost};
use crate::verbs::host::TextHost;

impl<H: TextHost> TextEdits<'_, H> {
    /// Every OCR layer pdfcer wrote in the session's current state, page by
    /// page ([`pdfcer_ocr::marker`]). Layers other software wrote carry no
    /// marker and are not listed.
    ///
    /// # Errors
    ///
    /// [`PageTreeError`] if the page tree cannot be walked.
    pub fn find_ocr_layers(&self) -> Result<Vec<OcrLayerRef>, PageTreeError> {
        pdfcer_ocr::marker::find_ocr_layers(&self.session.core().view())
    }
}

impl<H: TextMutHost> TextEditsMut<'_, H> {
    /// Add an invisible OCR text layer to one or more pages, as **one**
    /// undoable edit ([`CommandKind::AddOcrLayer`](pdfcer_session::kind::CommandKind::AddOcrLayer)).
    ///
    /// Plans against the session overlay, not the base revision, so a page
    /// edited earlier in the session contributes its edited `/Contents` and
    /// `/Resources`; running OCR after other edits is therefore safe. Every
    /// page's writes are committed together, so one undo removes the whole
    /// run and restores every page dictionary byte-identically.
    ///
    /// Duplicate page indices are refused: every page is planned against the
    /// pre-command graph, so two entries for one page would both append to
    /// its original `/Contents` and the second write would silently drop the
    /// first layer.
    ///
    /// The words in each [`OcrPageLayer::recognised`] must already be in PDF
    /// default user space, y-up ([`pdfcer_ocr::words_to_page_space`]);
    /// nothing here flips them.
    ///
    /// # Errors
    ///
    /// [`OcrLayerError`]: an encrypted document, an enforced-certified one, a
    /// `/Size`-hiding document, an out-of-range or duplicated page index, a
    /// page whose words all proved unplaceable, a non-dictionary page object,
    /// or exhausted object numbers. Every refusal happens before any object
    /// is allocated or committed, so the session and its undo stack are
    /// unchanged.
    ///
    /// # Returns
    ///
    /// One [`OcrLayerReport`] per requested page, in request order, carrying
    /// what was written and what was inferred. An empty `pages` slice returns
    /// an empty vector and commits nothing.
    pub fn add_ocr_layer(
        &mut self,
        pages: &[OcrPageLayer<'_>],
        opts: &OcrLayerOptions,
    ) -> Result<Vec<OcrLayerReport>, OcrLayerError> {
        let words: Vec<_> = pages.iter().map(|l| (l.page_index, l.recognised)).collect();
        pdfcer_ocr::verbs::add_ocr_layer(self.session, &words, opts)
    }

    /// Remove one OCR layer pdfcer wrote, as one undoable edit.
    ///
    /// The layer's content stream leaves the page's `/Contents`, and its font
    /// leaves the page's `/Font` resources unless the remaining content still
    /// selects that name. The stream and font objects are freed when no other
    /// page references them. Nothing else on the page changes.
    ///
    /// `layer` must come from [`TextEdits::find_ocr_layers`] on the current
    /// state; it is re-checked against the page, so a stale one is refused
    /// rather than removing whatever now sits at that object number.
    ///
    /// # Errors
    ///
    /// [`OcrLayerError::LayerNotFound`] if the page no longer carries that
    /// layer; otherwise the same guards as [`Self::add_ocr_layer`]. Every
    /// refusal happens before anything is committed.
    ///
    /// The outcome names the optional-content group the text was on, and
    /// each region group's group it used, with whether each is left with no
    /// content.
    pub fn remove_ocr_layer(
        &mut self,
        layer: &OcrLayerRef,
    ) -> Result<OcrLayerRemoval, OcrLayerError> {
        pdfcer_ocr::verbs::remove_ocr_layer(self.session, layer)
    }
}
