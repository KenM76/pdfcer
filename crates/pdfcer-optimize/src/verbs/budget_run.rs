//! The least lossy optimize that fits a byte budget: a binary search over
//! the quality ladder, each step planned, applied, written and undone.

use pdfcer_model::writer::{RebuildReport, SaveOptions};

use super::run::{OptimizeHost, apply_optimize, plan_optimize, save_optimized};
use crate::budget::{
    self, BudgetAttempt, BudgetError, BudgetFit, LAST_STEP, step_ceilings, step_settings,
};
use crate::{OptimizePlan, OptimizeSettings, OptimizedFile};
use pdfcer_session::apply;

type Trial = (OptimizePlan, OptimizedFile, Option<RebuildReport>);

/// The least lossy optimize of the session that fits `max_bytes`, applied.
///
/// # Errors
///
/// Planning, applying or writing a step failed.
pub fn optimize_to_budget<H: OptimizeHost>(
    host: &mut H,
    settings: &OptimizeSettings,
    max_bytes: u64,
    options: &SaveOptions,
) -> Result<BudgetFit, BudgetError> {
    let mut attempts: Vec<BudgetAttempt> = Vec::new();
    let mut done: Vec<Trial> = Vec::new();
    let mut run = |s: &mut H, step: usize| -> Result<(Trial, bool), BudgetError> {
        let (quality, ppi) = step_ceilings(settings, step);
        // A step the operator's lower ceilings made equal to one already
        // tried writes the same file; reuse it.
        let same = attempts
            .iter()
            .position(|a| a.step != 0 && (a.quality, a.ppi) == (quality, ppi));
        let trial = match same.and_then(|i| done.get(i)) {
            Some(t) => t.clone(),
            None => budget_trial(s, settings, step, options)?,
        };
        let bytes = budget::written_len(&trial.1);
        done.push(trial.clone());
        attempts.push(BudgetAttempt::new(step, quality, ppi, bytes));
        Ok((trial, bytes <= max_bytes))
    };
    let (mut best, mut step, mut met) = (run(host, 0)?, 0, true);
    if !best.1 {
        best = run(host, LAST_STEP)?;
        (step, met) = (LAST_STEP, best.1);
        // `hi` always fits; find the lowest step that does.
        let (mut lo, mut hi) = (1, LAST_STEP);
        while met && lo < hi {
            let mid = lo + (hi - lo) / 2;
            let trial = run(host, mid)?;
            if trial.1 {
                (best, step, hi) = (trial, mid, mid);
            } else {
                lo = mid + 1;
            }
        }
    }
    let ((plan, file, structure), _) = best;
    apply_optimize(host, &plan)?;
    Ok(BudgetFit::new(plan, file, structure, step, attempts, met))
}

fn budget_trial<H: OptimizeHost>(
    host: &mut H,
    settings: &OptimizeSettings,
    step: usize,
    options: &SaveOptions,
) -> Result<Trial, BudgetError> {
    let settings = step_settings(settings, step);
    let plan = plan_optimize(host.core(), &settings)?;
    let depth = host.core().undo.len();
    apply_optimize(host, &plan)?;
    let saved = save_optimized(host, &plan, options, &settings.structure);
    // An apply with nothing to commit pushes no command.
    if host.core().undo.len() > depth {
        apply::revert_last(host);
    }
    let (file, structure) = saved?;
    Ok((plan, file, structure))
}
