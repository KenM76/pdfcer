//! Preflight fixups on a session: one fixup over a scope, or every rule of
//! a profile that found something, as one undo step. The read-only planning
//! lives in `pdfcer_preflight::verbs::fixup_plan`.

use super::EditSession;
pub(super) use pdfcer_preflight::verbs::fixup_plan::Reach;

/// Read-only preflight verbs.
pub type Preflight<'a> = pdfcer_preflight::verbs::handle::Preflight<'a, EditSession>;
/// Mutating preflight verbs.
pub type PreflightMut<'a> = pdfcer_preflight::verbs::handle::PreflightMut<'a, EditSession>;

impl EditSession {
    /// The read-only preflight verbs.
    #[must_use]
    pub const fn preflight(&self) -> Preflight<'_> {
        Preflight::new(self)
    }

    /// The mutating preflight verbs.
    pub const fn preflight_mut(&mut self) -> PreflightMut<'_> {
        PreflightMut::new(self)
    }
}

#[cfg(test)]
#[path = "apply_fixup_tests.rs"]
mod tests;
