//! Widening hairlines: every stroke below a minimum printed width is raised,
//! in its own user space, to exactly the minimum (ISO 32000-2 §8.4.3.2).

use super::{EditError, EditSession};
use pdfcer_preflight::verbs::hairline_fix::HairlineFixHost;
pub use pdfcer_preflight::verbs::hairline_fix::HairlineFixReport;

impl EditSession {
    /// Deprecated: use `session.preflight_mut().fix_hairlines(..)`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.preflight_mut().fix_hairlines(..); forwarder: gui"
    )]
    pub fn fix_hairlines(
        &mut self,
        pages: &[usize],
        min_width_pt: f64,
    ) -> Result<HairlineFixReport, EditError> {
        self.preflight_mut().fix_hairlines(pages, min_width_pt)
    }
}

impl HairlineFixHost for EditSession {
    type Error = EditError;
}

#[cfg(test)]
#[path = "hairlines_tests.rs"]
mod tests;
