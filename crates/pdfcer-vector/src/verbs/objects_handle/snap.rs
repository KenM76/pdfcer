//! Snap targets for a page of the session.

use std::collections::BTreeSet;

use super::*;
use crate::{PageObjects, SnapGeometry};
use crate::verbs::surgery::page_at;
use pdfcer_model::object::ObjId;

impl<H: ObjectsHost> Objects<'_, H> {
    /// The snap targets of **every** object on `page_index`: what
    /// `annotations().markup_snap_geometry` reads, plus every other
    /// annotation, the page's ce dimensions and, when `model` is given, its
    /// images and text. Each geometry names its [`SnapGeometry::source`].
    ///
    /// A ce dimension ([`SnapSource::CeDimension`](crate::SnapSource::CeDimension))
    /// gives what is drawn and what it measured: a linear one its dimension
    /// line (both ends, the middle, the nearest point on it) and each
    /// extension line it draws (both ends); a circular one its centre and its
    /// circle's rim; an angular one its apex; a perimeter one its measured
    /// points; a centre mark its centre, its strokes and the rim of the
    /// circle it was fitted to. Each candidate names the ce dimension in
    /// [`SnapCandidate::ce_dimension`](crate::SnapCandidate::ce_dimension); a
    /// rim that is not drawn (a centre mark's) is offered with `drawn`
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
    /// `PageOutOfRange`; a page tree that cannot be read.
    pub fn page_snap_geometry(
        self,
        page_index: usize,
        model: Option<&PageObjects>,
        hidden_layers: &BTreeSet<ObjId>,
    ) -> Result<Vec<SnapGeometry>, H::Error> {
        let page = page_at(self.session.core(), page_index)?;
        Ok(crate::verbs::page_snap::page_snap_geometry(
            self.session.core(),
            page.id,
            model,
            hidden_layers,
        ))
    }
}
