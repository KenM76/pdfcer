//! [`EditSession::optimize_to_budget`]: the least lossy optimize that fits
//! a byte budget.

use super::EditSession;
use crate::optimize::OptimizeSettings;
use crate::optimize::budget::{BudgetError, BudgetFit};
use pdfcer_model::writer::SaveOptions;

impl EditSession {
    /// Moved: [`OptimizeMut::optimize_to_budget`](crate::edit::OptimizeMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.output_mut().optimize().optimize_to_budget(..); forwarder: gui"
    )]
    pub fn optimize_to_budget(
        &mut self,
        settings: &OptimizeSettings,
        max_bytes: u64,
        options: &SaveOptions,
    ) -> Result<BudgetFit, BudgetError> {
        self.output_mut()
            .optimize()
            .optimize_to_budget(settings, max_bytes, options)
    }
}
