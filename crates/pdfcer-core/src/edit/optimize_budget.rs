//! [`EditSession::optimize_to_budget`]: the least lossy optimize that fits
//! a byte budget.

use super::EditSession;
use crate::optimize::OptimizeSettings;
use crate::optimize::budget::{BudgetError, BudgetFit};
use crate::optimize::verbs::budget_run;
use pdfcer_model::writer::SaveOptions;

impl EditSession {
    /// Optimize with `settings`, made lossier step by step until the saved
    /// file fits in `max_bytes`, and leave the session holding the least
    /// lossy step that fits (or the last step, when none does) as one
    /// undoable command.
    ///
    /// Step 0 is `settings` as given; if it fits, nothing lossier is tried.
    /// Otherwise steps 1 to [`crate::optimize::budget::LAST_STEP`] write colour and grey
    /// images as JPEG at quality 80 down to 30, then resample them to 200
    /// down to 72 ppi (see [`crate::optimize::budget`]); the search bisects
    /// those steps. A ceiling already lower in `settings.images` is kept,
    /// and the operator's rules and per-object overrides win over the
    /// ladder. Bilevel and indexed images are never changed by the ladder.
    ///
    /// Each trial plans, applies and saves, then reverts its apply, so a
    /// search costs one full optimize per distinct step tried (at most six).
    ///
    /// # Errors
    ///
    /// [`BudgetError::Optimize`] when a step cannot be planned or applied,
    /// [`BudgetError::Write`] when it cannot be saved. The session is left
    /// as it was in either case.
    pub fn optimize_to_budget(
        &mut self,
        settings: &OptimizeSettings,
        max_bytes: u64,
        options: &SaveOptions,
    ) -> Result<BudgetFit, BudgetError> {
        budget_run::optimize_to_budget(self, settings, max_bytes, options)
    }
}
