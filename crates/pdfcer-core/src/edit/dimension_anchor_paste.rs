//! The anchor step of a clipboard paste: each pasted ce dimension's anchors
//! are re-pointed at the pasted copy of their target, or dropped and
//! disclosed when the target was not in the clip.

use std::collections::BTreeMap;

use super::{EditError, EditSession};
use pdfcer_dimension::{Anchor, DimensionId, Resolved};

impl EditSession {
    /// Re-point the anchors of the ce dimensions a paste placed, as ONE
    /// command; the report, one entry per anchored ce dimension.
    ///
    /// `pasted` maps a source id in the clip to the ce dimension placed for
    /// it; `anchored` is each placed ce dimension with its anchors as copied
    /// (targets named by source id). An anchor whose target was placed
    /// follows it; one whose target is not in the clip, or which no longer
    /// passes the anchor checks (a clip read from disk is untrusted), is
    /// dropped, its ce dimension reported detached and a disclosure pushed.
    pub(super) fn attach_pasted_anchors(
        &mut self,
        pasted: &BTreeMap<DimensionId, DimensionId>,
        anchored: &[(DimensionId, Vec<(usize, Anchor)>)],
        disclosures: &mut Vec<String>,
    ) -> Result<Vec<Resolved>, EditError> {
        Ok(pdfcer_dimension::verbs::attach_pasted_anchors(
            self,
            pasted,
            anchored,
            disclosures,
        )?)
    }
}
