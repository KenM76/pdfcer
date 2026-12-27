//! Scaling pages and their content.

use super::*;

impl<H: PageHost> PageOpsMut<'_, H> {
    /// Scale pages' content uniformly onto a new sheet size, as **one**
    /// undoable command (`Pass 364.0`).
    ///
    /// Each page's visible region (its crop box clipped to its media box)
    /// is mapped into the target by one uniform scale and a centring
    /// offset; [`ScaleMode`](crate::ScaleMode) picks fit (pad) or
    /// fill (crop), [`OrientationPolicy`](crate::OrientationPolicy)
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
    /// **Shared measurement scales.** A `/Measure` that only scaled pages
    /// use is rescaled in place. One a page outside `indices` also uses
    /// (or that two scaled pages need at different factors) is never
    /// rescaled in place, so the unscaled page keeps measuring as before:
    /// [`SharedMeasure::NewCopy`](crate::SharedMeasure) (the
    /// default) gives the scaled pages a rescaled copy;
    /// [`SharedMeasure::Reuse`](crate::SharedMeasure) points them
    /// at an existing measure that already carries the new factor (list the
    /// candidates with [`PageOps::matching_measures`]). Choose with
    /// [`ScaleRequest::with_shared_measure`](crate::ScaleRequest::with_shared_measure).
    ///
    /// **Shared viewports and annotations.** A viewport or annotation that
    /// is its own object and is also held by a page outside `indices` (or
    /// an indirect `/VP` or `/Annots` array both hold) is never moved in
    /// place: the scaled page gets a copy (the copy's `/P` names the scaled
    /// page; a copied annotation carries neither `/StructParent` nor `/NM`,
    /// each of which must be unique) and the unscaled page keeps the
    /// original byte for byte. Counted in the report as viewports and
    /// annotations copied.
    ///
    /// The report gives, per page, the scale factor, offset and mode (rule
    /// 4) plus counts of what moved, how many measures were rescaled in
    /// place, copied and reused, and names geospatial measures left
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
    /// - [`EditError::ScaleRefused`] also for a measurement scale the new
    ///   size would turn into a number a PDF cannot hold, and for a
    ///   `Reuse` target that is not a rectilinear measure or does not carry
    ///   the factor a page needs.
    /// - [`EditError::ScaleRefused`] for a shared annotation that is linked
    ///   to a pop-up, a reply or a form field (`/Popup`, `/IRT`, `/Parent`,
    ///   a pop-up or widget), which a copy would leave pointing the wrong
    ///   way; the error names the page and the annotation.
    /// - [`EditError::CertificationForbidsChange`], as
    ///   [`EditSession::rotate_pages`].
    /// - [`EditError::PageOutOfRange`], [`EditError::PageTree`],
    ///   [`EditError::NotADictionary`].
    ///
    /// # Examples
    ///
    /// ```ignore
    /// use pdfcer_model::document::Document;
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
    /// session.history_mut().undo();
    /// assert!(!session.history().is_modified());
    /// # Ok(())
    /// # }
    /// ```
    pub fn scale_pages(
        &mut self,
        indices: &[usize],
        request: &crate::ScaleRequest,
    ) -> Result<crate::ScaleReport, H::Error> {
        Ok(crate::verbs::scale_pages(
            self.session,
            indices,
            request,
            |s| {
                pdfcer_dimension::verbs::read_model(s.core())
                    .dimensions()
                    .iter()
                    .filter_map(|d| d.annot)
                    .collect()
            },
        )?)
    }
}

impl<H: PageHost> PageOps<'_, H> {
    /// The existing measurement scales (indirect `/Measure` objects used by
    /// a page's viewports or annotations) whose rectilinear conversion
    /// factor equals `factor` within [`FACTOR_TOLERANCE`](crate::shared_measure::FACTOR_TOLERANCE), for choosing a
    /// [`SharedMeasure::Reuse`](crate::SharedMeasure) target.
    /// Read-only.
    ///
    /// `factor` is the number the scaled page's `/X` first number format
    /// would carry: the present `/C` divided by the page's scale.
    ///
    /// # Errors
    ///
    /// [`EditError::PageTree`] when the page tree cannot be walked.
    pub fn matching_measures(&self, factor: f64) -> Result<Vec<crate::MatchingMeasure>, H::Error> {
        Ok(crate::matching_measures(self.session.core(), factor)
            .map_err(PageEditError::PageTree)?)
    }

    /// The measurement scales that scaling `pages` with `request` would
    /// leave shared with pages outside `pages`, so a dialog can ask what to
    /// do ([`ScaleRequest::with_shared_measure`](crate::ScaleRequest::with_shared_measure))
    /// only when there is something to ask. Read-only.
    ///
    /// One [`SharedMeasureFinding`](crate::SharedMeasureFinding) per shared
    /// indirect rectilinear `/Measure` and per factor the scaled pages need,
    /// ascending by object number. `factor` is exactly the value
    /// `scale_pages` computes (the present `/C` divided by the page's scale,
    /// placement and `/UserUnit` included): hand it to
    /// [`matching_measures`](Self::matching_measures) to list scales that
    /// can be reused. Empty means nothing is shared and nothing needs
    /// asking. A measure only scaled pages use, a geospatial measure and one
    /// written directly inside a viewport are never listed.
    ///
    /// # Errors
    ///
    /// [`EditError::MediaBoxDegenerate`] for a bad target size or a page
    /// whose crop box misses its media box; [`EditError::PageOutOfRange`];
    /// [`EditError::PageTree`].
    pub fn shared_measures(
        &self,
        pages: &[usize],
        request: &crate::ScaleRequest,
    ) -> Result<Vec<crate::SharedMeasureFinding>, H::Error> {
        Ok(crate::verbs::shared_measures(
            self.session.core(),
            pages,
            request,
        )?)
    }
}
