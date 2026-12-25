//! Optimize on a session: [`EditSession::plan_optimize`],
//! [`EditSession::apply_optimize`] and [`EditSession::save_optimized`].

use super::EditSession;
use super::optimize_cleanup::Fold;
use crate::optimize::objects::ObjectDiscard;
use crate::optimize::verbs::run::{self, OptimizeHost};
use crate::optimize::{CleanupPlan, OptimizeError, OptimizePlan, OptimizeSettings, OptimizedFile};
use pdfcer_attach::doc_metadata::MetadataItem;
use pdfcer_model::writer::{RebuildOptions, RebuildReport, SaveOptions, SaveReport, WriteError};

impl EditSession {
    /// Plan an optimize run over the session as it stands, performing every
    /// encoding in memory (see [`crate::optimize`]). Changes nothing.
    ///
    /// Categories and page uses come from a space audit of the file as
    /// opened; an object created in this session has neither, so only id,
    /// size and filter constraints select it.
    ///
    /// # Errors
    ///
    /// [`OptimizeError::Refused`] for an encrypted document, or a signed one
    /// without [`OptimizeSettings::allow_signed`].
    ///
    /// # Example
    ///
    /// ```
    /// # use pdfcer_core::{edit::EditSession, optimize::Preset};
    /// # use pdfcer_model::document::Document;
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/synthetic/hello.pdf"))?;
    /// let session = EditSession::new(Document::from_bytes(bytes)?);
    /// let plan = session.plan_optimize(&Preset::Standard.settings())?;
    /// println!("{} streams, {} B saved", plan.changes.len(), plan.stream_saving());
    /// # Ok(()) }
    /// ```
    pub fn plan_optimize(
        &self,
        settings: &OptimizeSettings,
    ) -> Result<OptimizePlan, OptimizeError> {
        run::plan_optimize(&self.core, settings)
    }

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
        run::apply_optimize(self, plan)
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
    /// As [`Self::to_full_bytes`], and [`WriteError::RewriteReload`] if the
    /// rewrite cannot be reloaded for the rebuild.
    pub fn save_optimized(
        &self,
        plan: &OptimizePlan,
        options: &SaveOptions,
        structure: &RebuildOptions,
    ) -> Result<(OptimizedFile, Option<RebuildReport>), WriteError> {
        run::save_optimized(self, plan, options, structure)
    }
}

impl OptimizeHost for EditSession {
    fn apply_cleanup(
        &mut self,
        plan: &CleanupPlan,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        EditSession::apply_cleanup(self, plan, fold)
    }
    fn apply_discard(
        &mut self,
        items: &[MetadataItem],
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        EditSession::apply_discard(self, items, fold)
    }
    fn apply_discard_objects(
        &mut self,
        items: &[ObjectDiscard],
        smooth_tolerance: f64,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        EditSession::apply_discard_objects(self, items, smooth_tolerance, fold)
    }
    fn apply_unembed(
        &mut self,
        plan: &OptimizePlan,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        EditSession::apply_unembed(self, plan, fold)
    }
    fn to_full_bytes(&self, options: &SaveOptions) -> Result<(Vec<u8>, SaveReport), WriteError> {
        EditSession::to_full_bytes(self, options)
    }
}

#[cfg(test)]
#[path = "optimize_resubset_tests.rs"]
mod resubset_tests;
