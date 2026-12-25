//! The OCR text layer and Bates numbering verbs.

use super::*;

impl EditSession {
    /// **Add an invisible OCR text layer to one or more pages, as ONE
    /// undoable edit** (ISO 32000-1 §9.3.6 Table 106 rendering mode 3).
    ///
    /// # WHY THIS EXISTS BESIDE THE ONE-SHOT, WHICH IS THE WHOLE POINT
    ///
    /// [`pdfcer_ocr::layer::add_ocr_layer`] takes an immutable [`Document`]
    /// and returns **a whole new PDF**. That makes recognition the one
    /// capability in pdfcer that is not an edit, and the consequence reaches
    /// the operator: a shell holding an open session can only offer him *"here
    /// is a different file, somewhere else"*, because the bytes recognition
    /// produced are **not the session**. Its own in-place save path — temp
    /// file, atomic rename, over the original — cannot be used on a document
    /// it does not have.
    ///
    /// The operator's words, relayed on the request channel: *"Why do I have
    /// to save a copy instead of just go back into my pdf and save over it?"*
    /// Six OCR tools were surveyed and **zero of six** force a Save-As on the
    /// open-document path.
    ///
    /// # AND IT CLOSES A TRAP AT THE ROOT RATHER THAN AT THE GUARD
    ///
    /// The one-shot reads the document's **base** revision. A shell that ran
    /// it after any edit would get a recognised copy that **silently omitted
    /// that edit** — so the honest thing, and what the consuming shell did,
    /// is refuse to run OCR once `edit_epoch != 0`. But `edit_epoch` never
    /// returns to zero, not even after a successful save, so **OCR died for
    /// the rest of the session the first time anything was edited and saved.**
    ///
    /// A session verb removes the divergence instead of policing it: this
    /// plans against [`Self::graph`] — the session overlay — so a page edited
    /// earlier in the session contributes **its edited** `/Contents` and
    /// `/Resources` to the append. There is no base-revision divergence left
    /// to protect against, and therefore no reason to refuse.
    ///
    /// # One command, however many pages
    ///
    /// Recognising forty pages and then pressing undo forty times is not a
    /// feature. Every page's writes are accumulated and committed as a single
    /// [`CommandKind::AddOcrLayer`], so one undo removes the whole run and
    /// restores every page dictionary byte-identically. This is also why the
    /// loop below allocates and plans but never commits — `commit` is called
    /// once, after it (`R179`/`R49`, and `tools/check-one-commit-per-command.py`
    /// is the gate that says so).
    ///
    /// # Duplicate page indices are REFUSED, and the reason is not tidiness
    ///
    /// Every page is planned against the graph as it stands **before** the
    /// command is committed. Two entries naming the same page would therefore
    /// both append to that page's *original* `/Contents`, and the second
    /// page-dictionary write would silently clobber the first — one layer
    /// written, one layer paid for and lost, and a report claiming both.
    /// Refusing is the only answer that is not a quiet wrong result.
    ///
    /// # Coordinates
    ///
    /// The words in each [`OcrPageLayer::recognised`] must already be in **PDF
    /// default user space, y-up** — run
    /// [`words_to_page_space`](pdfcer_ocr::words_to_page_space) on raw engine
    /// output first. Nothing here flips anything, deliberately: a second place
    /// that could flip is a second place that could flip twice.
    ///
    /// # Errors
    ///
    /// `OcrLayerError` — an encrypted document, an enforced-certified one, a
    /// `/Size`-hiding document, an out-of-range or duplicated page index, a
    /// page whose words all proved unplaceable, a non-dictionary page object,
    /// or exhausted object numbers. **Every refusal happens before any object
    /// is allocated and before anything is committed**, so a rejected run
    /// leaves the session exactly as it found it — including its undo stack.
    ///
    /// # Returns
    ///
    /// One [`OcrLayerReport`](pdfcer_ocr::layer::OcrLayerReport) per requested
    /// page, in request order, each carrying what was written and what was
    /// inferred. An empty `pages` slice is a no-op: it returns an empty vector
    /// and **commits nothing**, so it does not leave an undo entry that would
    /// undo nothing.
    pub fn add_ocr_layer(
        &mut self,
        pages: &[OcrPageLayer<'_>],
        opts: &pdfcer_ocr::layer::OcrLayerOptions,
    ) -> Result<Vec<pdfcer_ocr::layer::OcrLayerReport>, pdfcer_ocr::layer::OcrLayerError> {
        let words: Vec<_> = pages.iter().map(|l| (l.page_index, l.recognised)).collect();
        pdfcer_ocr::verbs::add_ocr_layer(self, &words, opts)
    }

    /// Every OCR layer pdfcer wrote in the session's current state, page by
    /// page ([`pdfcer_ocr::marker`]). Layers other software wrote carry no
    /// marker and are not listed.
    ///
    /// # Errors
    ///
    /// [`PageTreeError`](pdfcer_model::page_tree::PageTreeError) if the page tree
    /// cannot be walked.
    pub fn find_ocr_layers(
        &self,
    ) -> Result<Vec<pdfcer_ocr::marker::OcrLayerRef>, pdfcer_model::page_tree::PageTreeError> {
        pdfcer_ocr::marker::find_ocr_layers(&self.view())
    }

    /// **Remove one OCR layer pdfcer wrote**, as one undoable edit.
    ///
    /// The layer's content stream leaves the page's `/Contents`, and its font
    /// leaves the page's `/Font` resources unless the page's remaining content
    /// still selects that name. The stream and font objects are freed when no
    /// other page references them. Nothing else on the page changes.
    ///
    /// `layer` must come from [`Self::find_ocr_layers`] on the current state;
    /// it is re-checked against the page, so a stale one is refused rather
    /// than removing whatever now sits at that object number.
    ///
    /// # Errors
    ///
    /// [`OcrLayerError::LayerNotFound`](pdfcer_ocr::layer::OcrLayerError::LayerNotFound)
    /// if the page no longer carries that layer; otherwise the same guards as
    /// [`Self::add_ocr_layer`] (encryption, certification, hidden objects).
    /// Every refusal happens before anything is committed.
    ///
    /// The outcome names the optional-content group the text was on, and
    /// each region group's group it used, with whether each is left with no
    /// content.
    pub fn remove_ocr_layer(
        &mut self,
        layer: &pdfcer_ocr::marker::OcrLayerRef,
    ) -> Result<pdfcer_ocr::layer::OcrLayerRemoval, pdfcer_ocr::layer::OcrLayerError> {
        pdfcer_ocr::verbs::remove_ocr_layer(self, layer)
    }

    /// **Bates-number pages**: stamp `first`, `first + 1`, … on the selected
    /// pages in document order, as page content.
    ///
    /// Each label is Helvetica (standard 14, not embedded) in black, placed by
    /// [`pdfcer_pagemarks::bates::label_matrix`] so it reads upright at `stamp.position`
    /// on the displayed page whatever its `/Rotate`. It is marked
    /// `/Artifact << /Type /Pagination /Subtype /Bates >>` (ISO 32000-2
    /// §14.8.2.2.2 Table 363), so text extraction and accessibility tools
    /// can tell it from the page's own text.
    ///
    /// The page's existing content is wrapped, not rewritten, whenever it
    /// could leave graphics state in effect ([`page_tree::OverlayAppend`]),
    /// so a transformation the page leaves behind cannot move the label
    /// (§8.4.2); each label stream is its own `q … Q`. Existing content
    /// streams stay byte-identical. The font is added to the page's
    /// `/Resources` under an unused name, materialising inherited resources
    /// onto the page (§7.7.3.4).
    ///
    /// Lands as one [`CommandKind::StampBates`] undo entry. A page already
    /// carrying a Bates label gets a second one; to replace a set, call
    /// [`Self::remove_bates`] first.
    ///
    /// # Errors
    ///
    /// Checked before anything is written, so a refusal leaves the session
    /// unchanged:
    /// - [`EditError::DocumentEncrypted`], a certification forbidding page
    ///   changes, or [`EditError::ObjectCreationWouldExposeHiddenObjects`];
    /// - [`EditError::Bates`] for a bad numbering, margin or size, an empty
    ///   page selection, a last number wider than the digit count, or a
    ///   label wider than the room its position has on its page (displayed
    ///   width less `margin`; the whole width when centred);
    /// - [`EditError::PageOutOfRange`] for a page past the end.
    pub fn stamp_bates(
        &mut self,
        stamp: &pdfcer_pagemarks::bates::BatesStamp,
        first: u64,
    ) -> Result<pdfcer_pagemarks::bates::BatesOutcome, EditError> {
        Ok(pdfcer_pageops::verbs::stamp_bates(self, stamp, first)?)
    }

    /// **Remove Bates labels** that [`Self::stamp_bates`] wrote from the
    /// selected pages (`None`: every page).
    ///
    /// A label is recognised only by the exact stream `stamp_bates` writes,
    /// so another producer's Bates numbers, and text that merely looks like
    /// one, are never touched. Every other `/Contents` entry is kept in
    /// order, verbatim, except that an overlay wrapper left with nothing
    /// after it is removed too ([`page_tree::remove_overlays`]). The
    /// label's font resource entry is dropped when no remaining stream on the
    /// page names it. The removed objects become unreferenced; an incremental
    /// save still carries them in the earlier revision.
    ///
    /// Lands as one [`CommandKind::RemoveBates`] undo entry, or none when no
    /// selected page carries a label (the result is then empty).
    ///
    /// # Errors
    ///
    /// Checked before anything is written: [`EditError::DocumentEncrypted`],
    /// a certification forbidding page changes, or
    /// [`EditError::PageOutOfRange`] for a page past the end.
    pub fn remove_bates(
        &mut self,
        pages: Option<&[usize]>,
    ) -> Result<pdfcer_pagemarks::bates::BatesRemoval, EditError> {
        Ok(pdfcer_pageops::verbs::remove_bates(self, pages)?)
    }
}
