//! Snap targets for a page of the session: markups (pdfcer-gui request G281)
//! and every other page object (G324).

use std::collections::BTreeSet;

use super::{EditError, EditSession};
use crate::vector::{PageObjects, SnapGeometry};
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Page;

impl EditSession {
    /// The snap targets of **every** object on `page_index`, for
    /// [`snap_candidates_with_markups`](crate::vector::snap_candidates_with_markups):
    /// what `annotations().markup_snap_geometry` reads, plus every other annotation
    /// ([`annotation_snap_geometry`](pdfcer_vector::annotation_snap_geometry)), the page's ce dimensions and, when
    /// `model` is given, its images and text ([`content_snap_geometry`](pdfcer_vector::content_snap_geometry)).
    /// Each geometry names its [`SnapGeometry::source`].
    ///
    /// A ce dimension ([`SnapSource::CeDimension`](pdfcer_vector::SnapSource::CeDimension)) gives what is drawn and
    /// what it measured: a linear one its dimension line (both ends, the
    /// middle, the nearest point on it) and each extension line it draws
    /// (both ends); a circular one its centre and its circle's rim; an
    /// angular one its apex; a perimeter one its measured points; a centre
    /// mark its centre, its strokes and the rim of the circle it was fitted
    /// to. Each candidate names the ce dimension in
    /// [`SnapCandidate::ce_dimension`](crate::vector::SnapCandidate::ce_dimension);
    /// a rim that is not drawn (a centre mark's) is offered with `drawn`
    /// `false`. One whose group is hidden is left out, as is one on a hidden
    /// layer.
    ///
    /// `model` is the page's decomposition, as passed to the query; `None`
    /// leaves images and text out. Paths stay the query's own, from `model`.
    /// `hidden_layers` is the set of layers switched off.
    ///
    /// Reads only. Build once per page and again after any edit to the page.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`]; a page tree that cannot be read.
    pub fn page_snap_geometry(
        &self,
        page_index: usize,
        model: Option<&PageObjects>,
        hidden_layers: &BTreeSet<ObjId>,
    ) -> Result<Vec<SnapGeometry>, EditError> {
        let page = self.snap_page(page_index)?;
        Ok(pdfcer_vector::verbs::page_snap::page_snap_geometry(
            &self.core,
            page.id,
            model,
            hidden_layers,
        ))
    }

    fn snap_page(&self, page_index: usize) -> Result<Page, EditError> {
        let pages = self.pages()?;
        let count = pages.len();
        pages
            .into_iter()
            .nth(page_index)
            .ok_or(EditError::PageOutOfRange {
                index: page_index,
                count,
            })
    }
}
