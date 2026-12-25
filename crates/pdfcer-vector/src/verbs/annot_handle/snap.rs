//! Snap targets for the markups of a page.

use super::*;
use crate::MarkupSnapGeometry;
use crate::verbs::page_snap::page_markup_snap_geometry;

impl<H: AnnotHost> Annotations<'_, H> {
    /// The snap targets of the markups on `page_index`, as the session
    /// currently holds them, for
    /// [`snap_candidates_with_markups`](crate::snap_candidates_with_markups).
    ///
    /// [`markup_snap_geometry`](crate::markup_snap_geometry) with the
    /// session's ce dimensions excluded: a ce dimension is placed by its own
    /// points, not snapped to as a markup. `hidden_layers` is the set of
    /// layers switched off, as `oc_is_hidden` takes it.
    ///
    /// Reads only. Build once per page and again after any edit to the page's
    /// annotations.
    ///
    /// # Errors
    ///
    /// [`AnnotEditError::PageOutOfRange`]; a page tree that cannot be read.
    pub fn markup_snap_geometry(
        self,
        page_index: usize,
        hidden_layers: &BTreeSet<ObjId>,
    ) -> Result<Vec<MarkupSnapGeometry>, H::Error> {
        let pages = pdfcer_model::page_tree::pages_in(self.session.core())?;
        let page = pages
            .get(page_index)
            .ok_or(AnnotEditError::PageOutOfRange {
                index: page_index,
                count: pages.len(),
            })?;
        Ok(page_markup_snap_geometry(
            self.session.core(),
            page.id,
            hidden_layers,
        ))
    }
}
