//! Snap targets for a page of the session: markups (pdfcer-gui request G281)
//! and every other page object (G324).

use std::collections::BTreeSet;

use super::{EditError, EditSession};
use crate::vector::{PageObjects, SnapGeometry};
use pdfcer_model::object::ObjId;

impl EditSession {
    /// Moved: [`Objects::page_snap_geometry`](crate::edit::Objects).
    #[deprecated(
        since = "0.201.0",
        note = "use session.objects().page_snap_geometry(..); forwarder: gui"
    )]
    pub fn page_snap_geometry(
        &self,
        page_index: usize,
        model: Option<&PageObjects>,
        hidden_layers: &BTreeSet<ObjId>,
    ) -> Result<Vec<SnapGeometry>, EditError> {
        self.objects()
            .page_snap_geometry(page_index, model, hidden_layers)
    }
}
