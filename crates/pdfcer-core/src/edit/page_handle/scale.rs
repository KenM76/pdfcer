//! Scaling pages and their content.

use super::PageOpsMut;
use crate::edit::*;

impl PageOpsMut<'_> {
    /// Scale pages' content uniformly onto a new sheet size, as **one**
    /// undoable command (`Pass 364.0`).
    ///
    /// Each page's visible region (its crop box clipped to its media box)
    /// is mapped into the target by one uniform scale and a centring
    /// offset; [`ScaleMode`](crate::pageops::ScaleMode) picks fit (pad) or
    /// fill (crop), [`OrientationPolicy`](crate::pageops::OrientationPolicy)
    /// whether the target turns to match each page. A `/Rotate` page is
    /// sized as displayed. The target is in points; a page with
    /// `/UserUnit` (§14.10.2 Table 30) gets it divided through.
    ///
    /// **Minimal diff (§5 of the architecture):** the page's own content
    /// streams are not touched. `/Contents` gains a new first stream,
    /// `q <scale> 0 0 <scale> <tx> <ty> cm <old region> re W n`, and a new
    /// last stream, `Q`. The clip keeps whatever the old crop box hid still
    /// hidden. `/MediaBox` becomes the target, as does every page box the
    /// page carries or inherits (`/CropBox`) or carries itself
    /// (`/BleedBox`, `/TrimBox`, `/ArtBox`).
    ///
    /// **What moves with the content:** annotation geometry (`/Rect`,
    /// `/QuadPoints`, `/InkList`, `/Vertices`, `/L`, `/CL`, `/Path`, `/RD`,
    /// leader lengths — a NoZoom annotation keeps its size and moves by its
    /// upper-left corner; a `/Redact` mark is never NoZoom, §12.5.6.23); appearance streams follow their `/Rect` by
    /// §12.5.5 unchanged; `/Measure` conversion factors (annotation and
    /// viewport) are rescaled so a measurement still reads the same value;
    /// viewports and article beads; every explicit destination naming a
    /// scaled page (`/XYZ`, `/FitH`, `/FitV`, `/FitR` and the `B` forms),
    /// wherever it sits. Each is written only if it changed.
    ///
    /// The report gives, per page, the scale factor, offset and mode (rule
    /// 4) plus counts of what moved, and names geospatial measures left
    /// unchanged.
    ///
    /// `indices` is sorted and de-duplicated. An empty selection is a
    /// no-op.
    ///
    /// # Errors
    ///
    /// All raised before anything is written:
    ///
    /// - [`EditError::MediaBoxDegenerate`] — a zero-area or non-finite
    ///   target, or a page whose crop box misses its media box.
    /// - [`EditError::ScaleRefusedCeDimensions`] — a selected page carries
    ///   ce dimensions.
    /// - [`EditError::ScaleRefused`] — a selected page carries a
    ///   `/Redact` mark whose `/Rect` or `/QuadPoints` cannot be mapped in
    ///   full to numbers a PDF real can hold.
    /// - [`EditError::CertificationForbidsChange`], as
    ///   [`EditSession::rotate_pages`].
    /// - [`EditError::PageOutOfRange`], [`EditError::PageTree`],
    ///   [`EditError::NotADictionary`].
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_core::document::Document;
    /// use pdfcer_core::edit::EditSession;
    /// use pdfcer_core::pageops::ScaleRequest;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let bytes: Vec<u8> =
    ///     include_bytes!("../../../../../fixtures/synthetic/hello.pdf").to_vec();
    /// let mut session = EditSession::new(Document::from_bytes(bytes)?);
    /// let was = session.pages()?[0].media_box;
    ///
    /// let half = ScaleRequest::new(was.width() / 2.0, was.height() / 2.0);
    /// let report = session.page_ops_mut().scale_pages(&[0], &half)?;
    ///
    /// assert_eq!(report.pages[0].placement.scale, 0.5);
    /// assert_eq!(session.pages()?[0].media_box.width(), was.width() / 2.0);
    /// session.undo();
    /// assert!(!session.is_modified());
    /// # Ok(())
    /// # }
    /// ```
    pub fn scale_pages(
        &mut self,
        indices: &[usize],
        request: &crate::pageops::ScaleRequest,
    ) -> Result<crate::pageops::ScaleReport, EditError> {
        Ok(pdfcer_pageops::verbs::scale_pages(
            self.session,
            indices,
            request,
            |s| {
                pdfcer_dimension::verbs::read_model(&s.core)
                    .dimensions()
                    .iter()
                    .filter_map(|d| d.annot)
                    .collect()
            },
        )?)
    }
}
