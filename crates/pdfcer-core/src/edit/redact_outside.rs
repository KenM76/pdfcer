//! Mark everything on a page **outside** a kept rectangle for redaction.

use super::{EditError, RedactionsMut};
use pdfcer_forms::annot_author::{Quad, RedactAppearance};
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;

/// Margin added around the outer extent, in points, so content whose
/// bounds touch the MediaBox edge is strictly inside a strip.
const OUTER_MARGIN: f64 = 1.0;

impl RedactionsMut<'_> {
    /// Mark for redaction everything on page `page_index` **outside**
    /// `keep`, as one `/Redact` annotation (ISO 32000-1 §12.5.6.23) whose
    /// `/QuadPoints` are the up-to-four strips around it.
    ///
    /// The outer extent is the page's MediaBox united with the painted
    /// bounds of every content object (plus a 1 pt margin), **not** the
    /// CropBox: content a crop hides, or content drawn off the MediaBox,
    /// is outside `keep` and must not survive the apply. Like every mark,
    /// this removes nothing until `Self::apply_redactions`; anything that
    /// crosses `keep`'s edge is caught by a strip and goes on apply.
    ///
    /// `keep` is clamped to the outer extent. This marks one page; a shell
    /// offering a page range calls it per page with that page's own
    /// rectangle.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`] for an unknown page;
    /// [`EditError::RedactOutsideNothing`] when `keep` covers the whole
    /// outer extent; [`EditError::VectorEditContent`] if the page content
    /// cannot be read; plus every refusal of `Self::add_redaction`.
    pub fn mark_redaction_outside(
        &mut self,
        page_index: usize,
        keep: Rect,
        appearance: &RedactAppearance,
    ) -> Result<ObjId, EditError> {
        let this = &mut *self.session;
        let pages = this.pages()?;
        let count = pages.len();
        let page = pages.get(page_index).ok_or(EditError::PageOutOfRange {
            index: page_index,
            count,
        })?;
        let mut outer = page.media_box;
        match this.objects_mut().page_objects(page_index) {
            Ok(model) => {
                let b = model.page_bbox();
                if !b.is_empty() {
                    outer = Rect::from_corners(
                        outer.llx.min(b.min.x),
                        outer.lly.min(b.min.y),
                        outer.urx.max(b.max.x),
                        outer.ury.max(b.max.y),
                    );
                }
            }
            Err(EditError::VectorEditNoContents { .. }) => {}
            Err(err) => return Err(err),
        }
        let outer = Rect::from_corners(
            outer.llx - OUTER_MARGIN,
            outer.lly - OUTER_MARGIN,
            outer.urx + OUTER_MARGIN,
            outer.ury + OUTER_MARGIN,
        );
        let quads = Quad::outside(keep, outer);
        if quads.is_empty() {
            return Err(EditError::RedactOutsideNothing { page_index });
        }
        this.redaction_mut()
            .add_redaction(page_index, &appearance.to_spec(quads))
    }
}
