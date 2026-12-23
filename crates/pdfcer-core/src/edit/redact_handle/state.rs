//! The session's redaction state: the residual scope, and whether a
//! redaction is applied or staged.

use super::{Redactions, RedactionsMut};

impl Redactions<'_> {
    /// How far beyond the marked regions this session's redaction may act.
    #[must_use]
    pub const fn residual_scope(self) -> crate::redact::ResidualScope {
        self.inner.session.redact_options.residual_scope
    }

    /// Whether a redaction has been APPLIED and finalized into this session
    /// ([`RedactionsMut::apply_redactions`]). This is a disclosure signal,
    /// not a save gate: an applied redaction collapses the session onto a
    /// clean full rewrite, so every save mode is safe.
    #[must_use]
    pub const fn has_applied_redaction(self) -> bool {
        self.inner.session.redacted
    }

    /// Whether a deferred redaction is staged
    /// ([`RedactionsMut::apply_redactions_deferred`]). While true, ordinary
    /// saves are refused; save via [`Redactions::save_applying_redaction`].
    #[must_use]
    pub const fn has_pending_redaction(self) -> bool {
        self.inner.session.redaction_pending
    }
}

impl RedactionsMut<'_> {
    /// Choose how far beyond the marked regions this session's redaction may
    /// act on text matching what was redacted.
    ///
    /// Applies to all three redaction paths — [`Self::apply_redactions`],
    /// [`Self::apply_redactions_deferred`] and
    /// [`Redactions::save_applying_redaction`] — and survives the collapse
    /// `apply_redactions` performs, so a second redaction in the same sitting
    /// uses the scope the operator chose rather than silently reverting to the
    /// default.
    ///
    /// Read [`crate::redact::ResidualScope`] before widening it: the widest
    /// setting edits text on pages the operator never marked.
    pub const fn set_residual_scope(&mut self, scope: crate::redact::ResidualScope) {
        self.inner.session.redact_options.residual_scope = scope;
    }

    /// Cancel a staged deferred redaction, restoring ordinary save behaviour.
    ///
    /// The session was never mutated by staging, so this simply clears the
    /// flag — no content is affected and undo is unchanged. Idempotent.
    pub const fn cancel_pending_redaction(&mut self) {
        self.inner.session.redaction_pending = false;
    }
}
