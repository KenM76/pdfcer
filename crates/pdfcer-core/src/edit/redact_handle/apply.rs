//! Applying marked redactions, now or at save.

use super::{Redactions, RedactionsMut};
use crate::edit::*;

impl<'a> Redactions<'a> {
    /// Apply a deferred redaction and return the clean, redacted full-rewrite
    /// bytes — the ONLY save that succeeds while a redaction is pending
    /// (`Pass 250.2`).
    ///
    /// Runs the removal ([`crate::redact::apply_redactions`]) over the session's
    /// CURRENT state (serialise → reload → redact) and returns the redacted
    /// bytes with the [`RedactionReport`](crate::redact::RedactionReport)
    /// disclosing exactly what was removed and any residual. It takes `&self`
    /// and does **not** mutate the session, so the operator's undo history
    /// survives the save untouched — they can save, keep editing, undo, and
    /// save again.
    ///
    /// The output is a single-revision full rewrite with the content already
    /// gone, so — exactly like the eager collapse — there is no un-redacted
    /// base in the bytes for any later save to leak. A shell verifies absence
    /// against these SAVED bytes, as before.
    ///
    /// # Errors
    ///
    /// The same [`RedactError`](crate::redact::RedactError) set as
    /// [`apply_redactions`](RedactionsMut::apply_redactions), notably
    /// [`RedactError::NothingToApply`](crate::redact::RedactError::NothingToApply)
    /// if the marks were edited away before the save.
    pub fn save_applying_redaction(
        self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, crate::redact::RedactionReport), crate::redact::RedactError> {
        let this = self.session;
        this.redact_current_state(options)
    }
}

impl RedactionsMut<'_> {
    /// Apply every `/Redact` mark in this session, removing the marked content
    /// **into the session** so the redaction is committed by the ordinary save
    /// verbs rather than written to a file immediately.
    ///
    /// # This FINALIZES the document and cannot be undone
    ///
    /// Redaction is a destructive, irreversible content removal. This verb
    /// implements it by **collapsing** the session: it serialises the current
    /// document (base + every edit, including the `/Redact` marks), runs the
    /// removal ([`crate::redact::apply_redactions`]), and adopts the redacted
    /// bytes as the session's new base with an empty edit/undo stack. The
    /// operator can keep editing afterward, but **cannot undo past the
    /// redaction** — a shell MUST disclose that before the operator commits.
    ///
    /// # Why no save mode is refused
    ///
    /// A redaction left in a dirty set over the original base would leak via
    /// `/Prev`. After the collapse there is no un-redacted base — the new base
    /// is a single-revision full rewrite with the content already gone — so an
    /// incremental save appends to clean bytes and cannot leak.
    ///
    /// The returned [`RedactionReport`](crate::redact::RedactionReport) is the
    /// disclosure of exactly what was removed and what residual remains; a shell
    /// verifies absence against the SAVED bytes, as before.
    ///
    /// # Errors
    ///
    /// - [`RedactError::NothingToApply`](crate::redact::RedactError::NothingToApply)
    ///   if the session carries no `/Redact` marks.
    /// - [`RedactError::Write`](crate::redact::RedactError::Write) if serialising
    ///   the session fails (e.g. a hybrid-reference base, R33).
    /// - [`RedactError::Reload`](crate::redact::RedactError::Reload) if pdfcer
    ///   cannot re-read its own output (an internal invariant).
    /// - Other [`RedactError`](crate::redact::RedactError) removal failures
    ///   (e.g. an undestroyable image) — the session is left UNCHANGED on any
    ///   error, so a failed apply never half-redacts.
    pub fn apply_redactions(
        &mut self,
    ) -> Result<crate::redact::RedactionReport, crate::redact::RedactError> {
        let this = &mut *self.session;
        use crate::redact::RedactError;
        // Serialise → reload → remove, over the current state (steps 1-3).
        let (redacted, report) = this.redact_current_state(&SaveOptions::default())?;
        // Adopt the redacted bytes as the new base. Only now, after the removal
        // has succeeded, is `self` touched -- so any earlier error leaves the
        // session exactly as it was (no half-redaction).
        let new_base = Document::from_bytes(redacted).map_err(RedactError::Reload)?;
        // Collapse: reset onto the clean base, preserving the one operator
        // setting the session carries, and mark it finalized (undo cleared).
        let order = this.quad_point_order;
        let redact_options = this.redact_options;
        *this = EditSession::new(new_base);
        this.quad_point_order = order;
        this.redact_options = redact_options;
        this.redacted = true;
        Ok(report)
    }

    /// Stage a **deferred** redaction: mark this session so that its content
    /// removal is carried out AT SAVE, by
    /// [`save_applying_redaction`](Redactions::save_applying_redaction), rather than
    /// eagerly collapsed like [`apply_redactions`](Self::apply_redactions)
    /// (`Pass 250.2`, `pdfcer-gui` request 2026-09-04).
    ///
    /// # Undo is fully preserved — that is the whole point
    ///
    /// Unlike the eager verb, this does **not** touch the session: base,
    /// overlay and the entire undo/redo history are left exactly as they were.
    /// The operator can keep editing and undo freely, including undoing edits
    /// made *before* staging the redaction. To un-stage the redaction itself,
    /// call [`cancel_pending_redaction`](EditSession::cancel_pending_redaction).
    ///
    /// # The cost: ordinary saves are refused while pending
    ///
    /// Because the un-redacted content is still live in the session, **every
    /// operation that writes a whole document refuses by name** until the
    /// redaction is applied via [`save_applying_redaction`](Redactions::save_applying_redaction)
    /// or cleared with [`cancel_pending_redaction`](EditSession::cancel_pending_redaction).
    /// This is the §4.1 leak-guard the eager collapse did not need. The complete
    /// refused-while-staged set (`Pass 250.2` + `Pass 250.3`):
    ///
    /// | verb | refusal |
    /// |---|---|
    /// | [`to_incremental_bytes`](EditSession::to_incremental_bytes) | [`WriteError::RedactionPending`](crate::writer::WriteError::RedactionPending) — would leak via `/Prev` |
    /// | [`to_full_bytes`](EditSession::to_full_bytes) | [`WriteError::RedactionPending`] — would emit the marks with content intact |
    /// | [`set_encryption`](EditSession::set_encryption) | [`EncryptError::RedactionPending`] — would encrypt the un-redacted content |
    /// | [`set_permissions`](EditSession::set_permissions) | [`EncryptError::RedactionPending`] — re-key re-serialises the un-redacted session |
    /// | [`remove_encryption`](EditSession::remove_encryption) | [`EncryptError::RedactionPending`] — full rewrite of the un-redacted session |
    ///
    /// The ONLY document-writing verb that succeeds while staged is
    /// `save_applying_redaction`, which performs the removal first. Any future
    /// whole-document writer MUST join this table.
    ///
    /// # What it returns
    ///
    /// A PREVIEW [`RedactionReport`](crate::redact::RedactionReport) — computed
    /// by running the removal over the current state and discarding the bytes —
    /// so a shell can disclose what *would* be removed before the operator
    /// commits. The actual removal at save re-runs over the then-current state,
    /// so if the operator edits in between, the saved result reflects the edits
    /// (and a shell re-verifies absence against the SAVED bytes, as always).
    ///
    /// # Errors
    ///
    /// The same [`RedactError`](crate::redact::RedactError) set as
    /// [`apply_redactions`](Self::apply_redactions); on any error the pending
    /// flag is NOT set, so a failed staging leaves an ordinary session.
    pub fn apply_redactions_deferred(
        &mut self,
    ) -> Result<crate::redact::RedactionReport, crate::redact::RedactError> {
        let this = &mut *self.session;
        // Run the removal now only to produce the disclosure preview; discard
        // the bytes. The flag is set only after this succeeds, so a failure
        // (no marks, hybrid base, undestroyable image) leaves the session
        // ordinary and saveable.
        let (_bytes, report) = this.redact_current_state(&SaveOptions::default())?;
        this.redaction_pending = true;
        Ok(report)
    }
}
