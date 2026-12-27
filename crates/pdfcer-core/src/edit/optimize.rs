//! Optimize on a session: [`OptimizeView`] plans and saves, [`OptimizeMut`]
//! commits; the types live in `pdfcer_optimize::verbs::handle`.

use super::EditSession;
use super::optimize_cleanup::Fold;
use crate::optimize::objects::ObjectDiscard;
use crate::optimize::verbs::run::OptimizeHost;
use crate::optimize::{CleanupPlan, OptimizeError, OptimizePlan, OptimizeSettings, OptimizedFile};
use pdfcer_attach::doc_metadata::MetadataItem;
use pdfcer_model::writer::{RebuildOptions, RebuildReport, SaveOptions, SaveReport, WriteError};

/// Read-only optimize verbs.
pub type OptimizeView<'a> = crate::optimize::verbs::handle::OptimizeView<'a, EditSession>;
/// Mutating optimize verbs.
pub type OptimizeMut<'a> = crate::optimize::verbs::handle::OptimizeMut<'a, EditSession>;

impl EditSession {
    /// Deprecated: use `session.output().optimize()`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output().optimize(); forwarder: gui"
    )]
    pub const fn optimize(&self) -> OptimizeView<'_> {
        self.output().optimize()
    }

    /// Deprecated: use `session.output_mut().optimize()`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.output_mut().optimize(); forwarder: gui"
    )]
    pub const fn optimize_mut(&mut self) -> OptimizeMut<'_> {
        self.output_mut().optimize()
    }

    /// Moved: [`OptimizeView::plan_optimize`](crate::edit::OptimizeView).
    #[deprecated(
        since = "0.202.0",
        note = "use session.output().optimize().plan_optimize(..); forwarder: gui"
    )]
    pub fn plan_optimize(
        &self,
        settings: &OptimizeSettings,
    ) -> Result<OptimizePlan, OptimizeError> {
        self.output().optimize().plan_optimize(settings)
    }

    /// Moved: [`OptimizeMut::apply_optimize`](crate::edit::OptimizeMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().optimize().apply_optimize(..); forwarder: gui"
    )]
    pub fn apply_optimize(&mut self, plan: &OptimizePlan) -> Result<usize, OptimizeError> {
        self.output_mut().optimize().apply_optimize(plan)
    }

    /// Moved: [`OptimizeView::save_optimized`](crate::edit::OptimizeView).
    #[deprecated(
        since = "0.202.0",
        note = "use session.output().optimize().save_optimized(..); forwarder: gui"
    )]
    pub fn save_optimized(
        &self,
        plan: &OptimizePlan,
        options: &SaveOptions,
        structure: &RebuildOptions,
    ) -> Result<(OptimizedFile, Option<RebuildReport>), WriteError> {
        self.output()
            .optimize()
            .save_optimized(plan, options, structure)
    }
}

impl OptimizeHost for EditSession {
    fn apply_cleanup(
        &mut self,
        plan: &CleanupPlan,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        crate::edit::optimize_cleanup::apply_cleanup(self, plan, fold)
    }
    fn apply_discard(
        &mut self,
        items: &[MetadataItem],
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        crate::edit::optimize_discard::apply_discard(self, items, fold)
    }
    fn apply_discard_objects(
        &mut self,
        items: &[ObjectDiscard],
        smooth_tolerance: f64,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        crate::edit::optimize_objects::apply_discard_objects(self, items, smooth_tolerance, fold)
    }
    fn apply_unembed(
        &mut self,
        plan: &OptimizePlan,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        crate::edit::optimize_fonts::apply_unembed(self, plan, fold)
    }
    fn to_full_bytes(&self, options: &SaveOptions) -> Result<(Vec<u8>, SaveReport), WriteError> {
        EditSession::to_full_bytes(self, options)
    }
}

#[cfg(test)]
#[path = "optimize_resubset_tests.rs"]
mod resubset_tests;
