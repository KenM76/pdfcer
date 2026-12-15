//! Font work in an optimize run: removing embedded font programs through
//! [`crate::font_unembed`], planned with the rest of the run and committed
//! in its one undo entry.

use super::optimize_cleanup::Fold;
use super::{EditError, EditSession};
use crate::optimize::verbs::unembed;
use crate::optimize::{OptimizeError, OptimizePlan, OptimizeSettings};

impl EditSession {
    /// Plan [`OptimizeSettings::unembed`] into `plan`. A freed program is
    /// dropped from the stream changes, since nothing is left to recompress.
    pub(super) fn plan_unembed(
        &self,
        plan: &mut OptimizePlan,
        settings: &OptimizeSettings,
        notes: &mut Vec<String>,
    ) {
        unembed::plan_unembed(&self.core, plan, settings, notes);
    }

    /// [`OptimizeError::StalePlan`] when the fonts the plan unembeds would
    /// now be planned differently.
    pub(super) fn check_unembed_fresh(&self, plan: &OptimizePlan) -> Result<(), OptimizeError> {
        unembed::check_unembed_fresh(&self.core, plan)
    }

    /// Unembed the planned fonts into the run's undo entry; the number of
    /// fonts unembedded.
    pub(super) fn apply_unembed(
        &mut self,
        plan: &OptimizePlan,
        fold: &mut Fold,
    ) -> Result<usize, OptimizeError> {
        let (Some(request), Some(planned)) = (&plan.unembed_request, &plan.unembed) else {
            return Ok(0);
        };
        if planned.is_empty() {
            return Ok(0);
        }
        match self.unembed_fonts(request) {
            Ok(done) => {
                fold.absorb(self);
                Ok(done.targets.len())
            }
            Err(EditError::NoFontsToUnembed { .. }) => Ok(0),
            Err(e) => {
                fold.roll_back(self);
                Err(OptimizeError::UnembedFailed {
                    reason: e.to_string(),
                })
            }
        }
    }
}

#[cfg(test)]
#[path = "optimize_fonts_tests.rs"]
mod tests;
