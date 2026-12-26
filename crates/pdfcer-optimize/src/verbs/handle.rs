//! The optimize feature handles: [`OptimizeView`] plans and saves,
//! [`OptimizeMut`] commits.

use pdfcer_model::writer::{RebuildOptions, RebuildReport, SaveOptions, WriteError};

use super::budget_run;
use super::run::{self, OptimizeHost};
use crate::budget::{BudgetError, BudgetFit};
use crate::{OptimizeError, OptimizePlan, OptimizeSettings, OptimizedFile};

/// Read-only optimize verbs over a session.
pub struct OptimizeView<'a, H> {
    session: &'a H,
}

impl<H> Clone for OptimizeView<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<H> Copy for OptimizeView<'_, H> {}

impl<'a, H> OptimizeView<'a, H> {
    /// A handle over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

impl<H: OptimizeHost> OptimizeView<'_, H> {
    /// Plan an optimize run over the session as it stands, performing every
    /// encoding in memory . Changes nothing.
    ///
    /// Categories and page uses come from a space audit of the file as
    /// opened; an object created in this session has neither, so only id,
    /// size and filter constraints select it.
    ///
    /// # Errors
    ///
    /// [`OptimizeError::Refused`] for an encrypted document, or a signed one
    /// without [`OptimizeSettings::allow_signed`].
    pub fn plan_optimize(
        &self,
        settings: &OptimizeSettings,
    ) -> Result<OptimizePlan, OptimizeError> {
        run::plan_optimize(self.session.core(), settings)
    }

    /// The full rewrite of this session, rebuilt under `structure`, written
    /// **only if it is strictly smaller** than the file as opened (decision
    /// 191's whole-file rule) **or `plan` removes content**
    /// ([`OptimizePlan::removes_content`]): a removal the operator asked for
    /// is not dropped because it did not save bytes. `plan` is the one
    /// passed to [`Self::apply_optimize`]. The report is `None` when
    /// `structure` is all off and the file's structure was kept.
    /// Object streams are not packed in a document claiming PDF/A-1, which
    /// forbids them and cross-reference streams (ISO 19005-1 §6.1.4).
    ///
    /// # Errors
    ///
    /// As `to_full_bytes`, and [`WriteError::RewriteReload`] if the
    /// rewrite cannot be reloaded for the rebuild.
    pub fn save_optimized(
        &self,
        plan: &OptimizePlan,
        options: &SaveOptions,
        structure: &RebuildOptions,
    ) -> Result<(OptimizedFile, Option<RebuildReport>), WriteError> {
        run::save_optimized(self.session, plan, options, structure)
    }
}

/// Mutating optimize verbs over a session.
pub struct OptimizeMut<'a, H> {
    session: &'a mut H,
}

impl<'a, H> OptimizeMut<'a, H> {
    /// A handle over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

impl<H: OptimizeHost> OptimizeMut<'_, H> {
    /// Commit `plan` as ONE undoable command and return how many objects it
    /// rewrote or removed. Pair with [`Self::save_optimized`].
    ///
    /// # Errors
    ///
    /// [`OptimizeError::StalePlan`] when an object the plan rewrites has
    /// changed since planning, and [`OptimizeError::CleanupFailed`] when a
    /// clean-up deletion fails, [`OptimizeError::DiscardFailed`] or
    /// [`OptimizeError::ObjectDiscardFailed`] when a discarded item cannot
    /// be removed, [`OptimizeError::ResubsetFailed`] when a re-subset
    /// write cannot be made. Nothing is committed in any case.
    pub fn apply_optimize(&mut self, plan: &OptimizePlan) -> Result<usize, OptimizeError> {
        run::apply_optimize(self.session, plan)
    }

    /// Optimize with `settings`, made lossier step by step until the saved
    /// file fits in `max_bytes`, and leave the session holding the least
    /// lossy step that fits (or the last step, when none does) as one
    /// undoable command.
    ///
    /// Step 0 is `settings` as given; if it fits, nothing lossier is tried.
    /// Otherwise steps 1 to [`crate::budget::LAST_STEP`] write colour and grey
    /// images as JPEG at quality 80 down to 30, then resample them to 200
    /// down to 72 ppi (see [`crate::budget`]); the search bisects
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
        budget_run::optimize_to_budget(self.session, settings, max_bytes, options)
    }
}
