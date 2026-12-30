//! The session operations the handle bodies share, each a thin call into a
//! feature crate over [`SessionHost::core`]. A private extension trait so
//! the bodies read `s.alloc_number()` and the public host trait stays small.

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::flatten_refusal::AnnotFlattenRefusalReason;
use pdfcer_forms::annot_author::AuthoredTextAnnot;
use pdfcer_forms::verbs::annot_burn::{self as burn, AnnotBurn, BurnTally};
use pdfcer_forms::verbs::annot_delete_guard::{self, AnnotDeleteFault};
use pdfcer_forms::verbs::markup_ap;
use pdfcer_forms::verbs::widget_icon;
use pdfcer_model::object::{Dict, ObjId};
use pdfcer_model::page_tree::{PageSlot, Rect, WrapStreams};
use pdfcer_model::span::ByteSpan;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::page_overlay;

use super::{AnnotEditError, AnnotHost, MarkupOptions, PageTreeError, StampLabelParameters};
use crate::annot_outcome::AnnotFlattenOutcome;
use crate::verbs::review_markup;

/// The overlay stream and the fonts it uses, by resource name.
type StagedOverlay = (ObjId, Vec<(Vec<u8>, ObjId)>);

pub(super) trait AnnotHostExt: AnnotHost {
    fn alloc_number(&mut self) -> Result<u32, AnnotEditError> {
        self.core_mut()
            .alloc_number()
            .ok_or(AnnotEditError::ObjectNumbersExhausted)
    }

    fn stage_bytes(&mut self, content: &[u8]) -> ByteSpan {
        self.core_mut().stage_bytes(content)
    }

    fn commit(&mut self, command: Command) {
        pdfcer_session::apply::commit(self, command);
    }

    fn page_slots(&self) -> Result<Vec<PageSlot>, PageTreeError> {
        pdfcer_model::page_tree::page_slots(self.core())
    }

    fn locate_annotation(
        &self,
        annot_id: ObjId,
    ) -> Result<(Annotation, Vec<Annotation>), AnnotEditError> {
        pdfcer_annot::verbs::locate_annotation(self.core(), annot_id)
    }

    fn annotation_author_target(
        &mut self,
        page_index: usize,
    ) -> Result<(Vec<PageSlot>, ObjId), AnnotEditError> {
        pdfcer_annot::verbs::annotation_author_target(self.core(), page_index)
    }

    fn check_certification_for_annotation(&self) -> Result<(), AnnotEditError> {
        pdfcer_annot::verbs::check_certification_for_annotation(self.core())
    }

    fn annots_append(
        &mut self,
        page_id: ObjId,
        new_ids: &[ObjId],
        slots: &[PageSlot],
    ) -> Result<Vec<ObjectWrite>, AnnotEditError> {
        pdfcer_annot::verbs::annots_append(self.core_mut(), page_id, new_ids, slots)
    }

    fn remove_from_annots(&self, updated: &mut Dict, remove: &[ObjId]) -> Option<ObjectWrite> {
        pdfcer_annot::verbs::remove_from_annots(self.core(), updated, remove)
    }

    fn stage_authored_icon(
        &mut self,
        authored: AuthoredTextAnnot,
        page_id: ObjId,
        options: &MarkupOptions,
    ) -> Result<
        (ObjId, Dict, Vec<ObjectWrite>),
        pdfcer_forms::verbs::markup_author::MarkupAuthorFault,
    > {
        let staged = pdfcer_forms::verbs::markup_author::stage_authored_icon(
            self.core_mut(),
            authored,
            page_id,
            &options.as_author_options(),
        )?;
        Ok((staged.annot_id, staged.annot, staged.ap_writes))
    }

    fn stamp_parameters_of(&self, annot: &Dict) -> Option<StampLabelParameters> {
        markup_ap::stamp_parameters_of(self.core(), annot)
    }

    fn deepest_state_for_author(&self, target: ObjId, author: &str) -> (ObjId, usize) {
        review_markup::deepest_state_for_author(self.core(), target, author)
    }

    fn three_d_poster_rebuild(
        &self,
        dict: &Dict,
        old_rect: Rect,
        new_rect: Rect,
    ) -> Option<(Dict, Vec<u8>)> {
        widget_icon::three_d_poster_rebuild(self.core(), dict, old_rect, new_rect)
    }

    fn annotation_deletion_guards(
        &self,
        annot_id: ObjId,
        target: &Annotation,
    ) -> Result<(), AnnotDeleteFault> {
        annot_delete_guard::annotation_deletion_guards(self.core(), annot_id, target)
    }

    fn annot_burn_plan(
        &self,
        a: &Annotation,
        rotate: u16,
    ) -> Result<(ObjId, [f64; 6]), AnnotFlattenRefusalReason> {
        burn::annot_burn_plan(self.core(), a, rotate)
    }

    fn annot_burn_of(&self, a: &Annotation, ap: ObjId, cm: [f64; 6]) -> AnnotBurn {
        burn::annot_burn_of(self.core(), a, ap, cm)
    }

    fn burn_overlay(
        &mut self,
        burns: Vec<AnnotBurn>,
        page_id: ObjId,
        slots: &[PageSlot],
        objects: &mut Vec<ObjectWrite>,
        outcome: &mut AnnotFlattenOutcome,
    ) -> Result<StagedOverlay, burn::AnnotBurnFault> {
        let mut tally = BurnTally::default();
        let staged =
            burn::burn_overlay(self.core_mut(), burns, page_id, slots, objects, &mut tally);
        outcome.grouped = outcome.grouped.saturating_add(tally.grouped);
        outcome.layered = outcome.layered.saturating_add(tally.layered);
        staged
    }

    fn append_page_content(
        &mut self,
        updated: &mut Dict,
        overlay_id: ObjId,
        wrap: &mut Option<WrapStreams>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(), AnnotEditError> {
        page_overlay::append_page_content(self.core_mut(), updated, overlay_id, wrap, objects)
            .ok_or(AnnotEditError::ObjectNumbersExhausted)
    }

    fn add_page_xobjects(
        &self,
        updated: &mut Dict,
        page_id: ObjId,
        xobjects: &[(Vec<u8>, ObjId)],
        slots: &[PageSlot],
    ) {
        page_overlay::add_page_xobjects(self.core(), updated, page_id, xobjects, slots);
    }
}

impl<H: AnnotHost + ?Sized> AnnotHostExt for H {}
