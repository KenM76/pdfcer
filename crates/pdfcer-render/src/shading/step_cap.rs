//! Telling a type 4 step-cap stop from any other `/Function` failure, so
//! the cut is disclosed under `max_ps_steps`.

use pdfcer_function::function::{FunctionError, PdfFunction};

use super::{ColorRamp, RAMP_SAMPLES, ShadingDiagnostics, ShadingFunction};
use crate::limits_reached::Limit;

/// The step cap `f` stopped at for `inputs`; `None` when it ran to its
/// end or failed another way.
pub(crate) fn step_cap(f: &PdfFunction, inputs: &[f64]) -> Option<usize> {
    match f.eval(inputs) {
        Err(FunctionError::StepLimit { limit }) => Some(limit),
        _ => None,
    }
}

impl ShadingFunction {
    /// [`step_cap`] of the first constituent function that stops at it.
    pub(crate) fn step_cap(&self, inputs: &[f64]) -> Option<usize> {
        let fs = match self {
            Self::Single(f) => std::slice::from_ref(f),
            Self::PerComponent(fs) => fs.as_slice(),
        };
        fs.iter().find_map(|f| step_cap(f, inputs))
    }
}

impl ShadingDiagnostics {
    /// Disclose a ramp with samples missing: `failed` always, and the step
    /// cap by name when a sample stopped at it.
    ///
    /// The samples are evaluated again to learn why they failed, which
    /// costs at most what building the ramp did.
    pub(super) fn note_ramp(
        &mut self,
        ramp: &ColorRamp,
        function: &ShadingFunction,
        domain: [f32; 2],
        failed: &str,
    ) {
        if ramp.is_complete() {
            return;
        }
        self.ramps_incomplete += 1;
        self.note(failed);
        let span = f64::from(domain[1] - domain[0]);
        #[allow(clippy::cast_precision_loss)]
        let at = |i: usize| f64::from(domain[0]) + span * i as f64 / (RAMP_SAMPLES - 1) as f64;
        if let Some(limit) = (0..RAMP_SAMPLES).find_map(|i| function.step_cap(&[at(i)])) {
            self.limits_reached.mark(Limit::PsSteps);
            self.note(&format!(
                "shading /Function stopped at the max_ps_steps limit of {limit}; the samples it stopped on paint nothing"
            ));
        }
    }
}
