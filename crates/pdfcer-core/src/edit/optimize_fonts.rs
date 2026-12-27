//! Font work in an optimize run: removing embedded font programs through
//! [`pdfcer_fontsub::font_unembed`], planned with the rest of the run and committed
//! in its one undo entry.

use super::optimize_cleanup::Fold;
use super::{EditError, EditSession};
use crate::optimize::{OptimizeError, OptimizePlan};

/// Unembed the planned fonts into the run's undo entry; the number of
/// fonts unembedded.
pub(super) fn apply_unembed(
    session: &mut EditSession,
    plan: &OptimizePlan,
    fold: &mut Fold,
) -> Result<usize, OptimizeError> {
    let (Some(request), Some(planned)) = (&plan.unembed_request, &plan.unembed) else {
        return Ok(0);
    };
    if planned.is_empty() {
        return Ok(0);
    }
    match session.fonts_mut().unembed_fonts(request) {
        Ok(done) => {
            fold.absorb(session);
            Ok(done.targets.len())
        }
        Err(EditError::NoFontsToUnembed { .. }) => Ok(0),
        Err(e) => {
            fold.roll_back(session);
            Err(OptimizeError::UnembedFailed {
                reason: e.to_string(),
            })
        }
    }
}

#[cfg(test)]
#[path = "optimize_fonts_tests.rs"]
mod tests;
