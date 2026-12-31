//! Render notes that name the limit behind a cut, and the page's whole
//! set of limits reached.

use pdfcer_function::function::PdfFunction;

use super::Diagnostics;
use crate::LimitsReached;
use crate::limits_reached::Limit;
use crate::page_budget::Refusal;

impl Diagnostics {
    /// Every render limit that cut content from this page or drew part of
    /// it coarser: [`Self::limits_reached`] with the shadings' own.
    ///
    /// A shell reads this rather than matching the wording of a note.
    #[must_use]
    pub fn all_limits_reached(&self) -> LimitsReached {
        self.limits_reached | self.shading.limits_reached
    }

    /// Note a cut and mark the limit that made it.
    pub(crate) fn cut(&mut self, limit: Limit, note: &[u8]) {
        self.limits_reached.mark(limit);
        self.note(note);
    }

    /// Note a stream or paint the page budget refused, under its limit.
    pub(crate) fn refused(&mut self, why: Refusal) {
        self.cut(why.limit(), why.note());
    }

    /// The soft-mask `/TR` table of `f`, disclosing a type 4 step-cap
    /// stop: the mask values it stopped on stay untransformed.
    pub(super) fn transfer_table(&mut self, f: &PdfFunction) -> [u8; 256] {
        let stopped =
            (0..=255u8).find_map(|i| crate::shading::step_cap(f, &[f64::from(i) / 255.0]));
        if let Some(limit) = stopped {
            let note = format!(
                "gs /SMask /TR: stopped at the max_ps_steps limit of {limit}; mask values it stopped on are used untransformed"
            );
            self.cut(Limit::PsSteps, note.as_bytes());
        }
        crate::mask_source::transfer_table(f)
    }

    /// Fold `other`'s soft-mask counters and limits reached into `self`.
    pub(super) fn merge_soft_masks(&mut self, other: &Self) {
        self.soft_masks_ignored += other.soft_masks_ignored;
        self.soft_masks_applied += other.soft_masks_applied;
        self.soft_mask_transfer_ignored += other.soft_mask_transfer_ignored;
        self.soft_masks_reset_stale += other.soft_masks_reset_stale;
        self.limits_reached |= other.limits_reached;
    }
}
