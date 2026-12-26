//! Preflight fixups on a session: one fixup over a scope, or every rule of
//! a profile that found something, as one undo step. The read-only planning
//! lives in `pdfcer_preflight::verbs::fixup_plan`.

use super::EditSession;
use crate::preflight::{Fixup, FixupReport, FixupScope, FixupTools, PreflightReport, Profile};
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

    /// Moved: [`PreflightMut::apply_fixup`](crate::edit::PreflightMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.preflight_mut().apply_fixup(..); forwarder: gui"
    )]
    pub fn apply_fixup(
        &mut self,
        fixup: &Fixup,
        scope: &FixupScope<'_>,
        tools: &FixupTools<'_>,
    ) -> FixupReport {
        self.preflight_mut().apply_fixup(fixup, scope, tools)
    }

    /// Moved: [`PreflightMut::apply_profile_fixups`](crate::edit::PreflightMut).
    #[deprecated(
        since = "0.202.0",
        note = "use session.preflight_mut().apply_profile_fixups(..); forwarder: gui"
    )]
    pub fn apply_profile_fixups(
        &mut self,
        profile: &Profile,
        report: &PreflightReport,
        tools: &FixupTools<'_>,
        suggest: bool,
    ) -> FixupReport {
        self.preflight_mut()
            .apply_profile_fixups(profile, report, tools, suggest)
    }
}

#[cfg(test)]
#[path = "apply_fixup_tests.rs"]
mod tests;
