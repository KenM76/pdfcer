//! Forwarders onto `pdfcer_forms::verbs::annot_burn`, shared by
//! [`EditSession::flatten_annotations`] and
//! [`EditSession::to_print_ready_bytes`].

use super::{
    AnnotBurn, AnnotFlattenOutcome, AnnotFlattenRefusalReason, EditError, EditSession,
    ObjectWrite, PageSlot,
};
use crate::object::ObjId;
use pdfcer_forms::verbs::annot_burn as burn;

/// `/XObject` resource names and what each resolves to.
type XObjectNames = Vec<(Vec<u8>, ObjId)>;

impl EditSession {
    /// The appearance stream of `a` and its ISO 32000-1 §12.5.5 placement on
    /// a page with effective `/Rotate` `rotate`, or why it has none to burn.
    pub(super) fn annot_burn_placement(
        &self,
        a: &crate::annot::Annotation,
        rotate: u16,
    ) -> Result<(ObjId, [f64; 6]), AnnotFlattenRefusalReason> {
        burn::annot_burn_placement(&self.core, a, rotate)
    }

    /// The appearance stream and §12.5.5 placement to burn `a` with, or why
    /// it is refused, checked in [`AnnotFlattenRefusalReason`] order.
    pub(super) fn annot_burn_plan(
        &self,
        a: &crate::annot::Annotation,
        rotate: u16,
    ) -> Result<(ObjId, [f64; 6]), AnnotFlattenRefusalReason> {
        burn::annot_burn_plan(&self.core, a, rotate)
    }

    /// The burn of `a`, whose appearance `ap` goes on the page at `cm`.
    pub(super) fn annot_burn_of(
        &self,
        a: &crate::annot::Annotation,
        ap: ObjId,
        cm: [f64; 6],
    ) -> AnnotBurn {
        burn::annot_burn_of(&self.core, a, ap, cm)
    }

    /// Stage the content stream drawing `burns` in order on `page_id`.
    /// Returns its id and the `/XObject` names the page must gain.
    pub(super) fn burn_overlay(
        &mut self,
        burns: Vec<AnnotBurn>,
        page_id: ObjId,
        slots: &[PageSlot],
        objects: &mut Vec<ObjectWrite>,
        outcome: &mut AnnotFlattenOutcome,
    ) -> Result<(ObjId, XObjectNames), EditError> {
        let mut tally = burn::BurnTally::default();
        let staged = burn::burn_overlay(&mut self.core, burns, page_id, slots, objects, &mut tally);
        outcome.grouped += tally.grouped;
        outcome.layered += tally.layered;
        Ok(staged?)
    }
}
