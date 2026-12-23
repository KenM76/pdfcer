//! The redaction feature handles, generic over the session that hosts them
//! (`pdfcer_core::edit::Redactions` and `RedactionsMut` wrap these over
//! `EditSession`): marking an area, deleting a mark, and applying the marks.
//!
//! Applying a redaction is the one exception to minimal-diff saving: the
//! covered content is removed, not hidden (`ARCHITECTURE.md` §5).

use pdfcer_forms::annot_author::RedactSpec;
use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use pdfcer_model::writer::SaveOptions;
use pdfcer_session::apply::SessionHost;

use super::MarkError;
use crate::{RedactError, RedactionReport, ResidualScope};

/// What the redaction handles need of the session beyond [`SessionHost`].
pub trait RedactHost: SessionHost {
    /// The host's refusal type; every mark error converts into it.
    type Error: From<MarkError>;

    /// Serialise the current state to one full revision, reload it and run
    /// the removal over it, without touching the session.
    ///
    /// # Errors
    ///
    /// The serialise, reload or removal refusal.
    fn redact_current_state(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, RedactionReport), RedactError>;

    /// Replace the session with a fresh one over `new_base`, keeping its
    /// quad-point order and redaction options, and record that a redaction
    /// was applied.
    fn adopt_redacted_base(&mut self, new_base: Document);

    /// Record that a redaction is pending: the marks stay in the session and
    /// only the clean save succeeds.
    fn defer_redaction(&mut self);

    /// How far beyond the marked regions the host's redaction may act.
    fn residual_scope(&self) -> ResidualScope;

    /// Choose the host's residual scope; it survives the collapse
    /// [`Self::adopt_redacted_base`] performs.
    fn set_residual_scope(&mut self, scope: ResidualScope);

    /// Whether a redaction has been applied and finalized into the host.
    fn has_applied_redaction(&self) -> bool;

    /// Whether a deferred redaction is staged on the host.
    fn has_pending_redaction(&self) -> bool;

    /// Clear the staged deferred redaction, restoring ordinary saves.
    fn cancel_pending_redaction(&mut self);
}

/// Read-only redaction queries, and the save that applies pending marks to
/// its output only; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Redactions<'a, H> {
    /// The borrowed host.
    pub session: &'a H,
}

impl<H> Clone for Redactions<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Redactions<'_, H> {}

impl<'a, H> Redactions<'a, H> {
    /// The redaction queries over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

impl<H: RedactHost> Redactions<'_, H> {
    /// How far beyond the marked regions this session's redaction may act.
    #[must_use]
    pub fn residual_scope(self) -> ResidualScope {
        self.session.residual_scope()
    }

    /// Whether a redaction has been APPLIED and finalized into this session
    /// (`RedactionsMut::apply_redactions`). This is a disclosure signal,
    /// not a save gate: an applied redaction collapses the session onto a
    /// clean full rewrite, so every save mode is safe.
    #[must_use]
    pub fn has_applied_redaction(self) -> bool {
        self.session.has_applied_redaction()
    }

    /// Whether a deferred redaction is staged
    /// (`RedactionsMut::apply_redactions_deferred`). While true, ordinary
    /// saves are refused; save via `Redactions::save_applying_redaction`.
    #[must_use]
    pub fn has_pending_redaction(self) -> bool {
        self.session.has_pending_redaction()
    }
}

/// Redaction edits over a mutable borrow of the host: each verb commits one
/// undoable command.
#[derive(Debug)]
pub struct RedactionsMut<'a, H> {
    /// The borrowed host.
    pub session: &'a mut H,
}

impl<'a, H> RedactionsMut<'a, H> {
    /// The redaction edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}

impl<H: RedactHost> RedactionsMut<'_, H> {
    /// Choose how far beyond the marked regions this session's redaction may
    /// act on text matching what was redacted.
    ///
    /// Applies to all three redaction paths — `Self::apply_redactions`,
    /// `Self::apply_redactions_deferred` and
    /// `Redactions::save_applying_redaction` — and survives the collapse
    /// `apply_redactions` performs, so a second redaction in the same sitting
    /// uses the scope the operator chose rather than silently reverting to the
    /// default.
    ///
    /// Read [`ResidualScope`] before widening it: the widest setting edits
    /// text on pages the operator never marked.
    pub fn set_residual_scope(&mut self, scope: ResidualScope) {
        self.session.set_residual_scope(scope);
    }

    /// Cancel a staged deferred redaction, restoring ordinary save behaviour.
    ///
    /// The session was never mutated by staging, so this simply clears the
    /// flag — no content is affected and undo is unchanged. Idempotent.
    pub fn cancel_pending_redaction(&mut self) {
        self.session.cancel_pending_redaction();
    }
}

impl<H: RedactHost> RedactionsMut<'_, H> {
    /// Author a `/Redact` redaction **mark** onto a page
    /// (§12.5.6.23) — the non-destructive first phase.
    ///
    /// The mark is a reviewable, saveable, round-trippable annotation
    /// (fuzzy-never-sneaky): the document can be saved marked-but-not-
    /// applied, and the operator can move or delete the mark before
    /// committing. The destructive removal is a **separate** operation
    /// ([`crate::apply_redactions`], R52 — apply is never a side
    /// effect of marking, and is separately confirmed).
    ///
    /// Shares every guard, the R45 staging buffer, and the X7 `/Annots`
    /// copy-on-write path with `EditSession::add_markup`. The authored
    /// preview appearance is a **red outline** (never a solid fill), so a
    /// marked region can never be mistaken for a completed redaction.
    ///
    /// # Errors
    ///
    /// The same guards as `EditSession::add_markup`.
    pub fn add_redaction(
        &mut self,
        page_index: usize,
        spec: &RedactSpec,
    ) -> Result<ObjId, H::Error> {
        Ok(crate::verbs::add_redaction(self.session, page_index, spec)?)
    }

    /// Remove ONE unapplied `/Redact` mark from the document, as a single
    /// undoable command — the per-mark reject that makes a bulk
    /// `mark_redactions_by_search` batch reviewable (rule 4), which
    /// a stack-shaped undo cannot.
    ///
    /// Refuses anything whose `/Subtype` is not `/Redact`; general deletion
    /// is `delete_annotation`.
    ///
    /// # What it changes
    ///
    /// 1. the reference is dropped from its page's `/Annots` (via
    ///    `remove_from_annots`, so inline, shared-indirect and
    ///    copy-on-write arrays are handled once);
    /// 2. the annotation and its `/AP` `/N` stream are marked deleted.
    ///
    /// **It changes nothing about the page's content**: an unapplied mark
    /// removed nothing, so there is nothing to restore. That is why this
    /// needs no confirmation while [`crate::apply_redactions`] does.
    ///
    /// # Errors
    ///
    /// `EditError::NotARedactionMark` if `annot_id` is not a `/Redact`
    /// annotation listed on a page (including a stale id from an already-
    /// removed mark); `EditError::DocumentEncrypted`;
    /// `EditError::CertificationForbidsChange`;
    /// `EditError::PageTree`. Every refusal happens before any mutation.
    pub fn delete_redaction_mark(&mut self, annot_id: ObjId) -> Result<(), H::Error> {
        Ok(crate::verbs::delete_redaction_mark(self.session, annot_id)?)
    }
}

impl<'a, H: RedactHost> Redactions<'a, H> {
    /// Apply a deferred redaction and return the clean, redacted full-rewrite
    /// bytes — the ONLY save that succeeds while a redaction is pending
    /// (`Pass 250.2`).
    ///
    /// Runs the removal ([`crate::apply_redactions`]) over the session's
    /// CURRENT state (serialise → reload → redact) and returns the redacted
    /// bytes with the [`RedactionReport`](RedactionReport)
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
    /// The same [`RedactError`](RedactError) set as
    /// [`apply_redactions`](RedactionsMut::apply_redactions), notably
    /// [`RedactError::NothingToApply`](RedactError::NothingToApply)
    /// if the marks were edited away before the save.
    pub fn save_applying_redaction(
        self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, RedactionReport), RedactError> {
        self.session.redact_current_state(options)
    }
}

impl<H: RedactHost> RedactionsMut<'_, H> {
    /// Apply every `/Redact` mark in this session, removing the marked content
    /// **into the session** so the redaction is committed by the ordinary save
    /// verbs rather than written to a file immediately.
    ///
    /// # This FINALIZES the document and cannot be undone
    ///
    /// Redaction is a destructive, irreversible content removal. This verb
    /// implements it by **collapsing** the session: it serialises the current
    /// document (base + every edit, including the `/Redact` marks), runs the
    /// removal ([`crate::apply_redactions`]), and adopts the redacted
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
    /// The returned [`RedactionReport`](RedactionReport) is the
    /// disclosure of exactly what was removed and what residual remains; a shell
    /// verifies absence against the SAVED bytes, as before.
    ///
    /// # Errors
    ///
    /// - [`RedactError::NothingToApply`](RedactError::NothingToApply)
    ///   if the session carries no `/Redact` marks.
    /// - [`RedactError::Write`](RedactError::Write) if serialising
    ///   the session fails (e.g. a hybrid-reference base, R33).
    /// - [`RedactError::Reload`](RedactError::Reload) if pdfcer
    ///   cannot re-read its own output (an internal invariant).
    /// - Other [`RedactError`](RedactError) removal failures
    ///   (e.g. an undestroyable image) — the session is left UNCHANGED on any
    ///   error, so a failed apply never half-redacts.
    pub fn apply_redactions(&mut self) -> Result<RedactionReport, RedactError> {
        let this = &mut *self.session;
        let (redacted, report) = this.redact_current_state(&SaveOptions::default())?;
        let new_base = Document::from_bytes(redacted).map_err(RedactError::Reload)?;
        this.adopt_redacted_base(new_base);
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
    /// call `cancel_pending_redaction`.
    ///
    /// # The cost: ordinary saves are refused while pending
    ///
    /// Because the un-redacted content is still live in the session, **every
    /// operation that writes a whole document refuses by name** until the
    /// redaction is applied via [`save_applying_redaction`](Redactions::save_applying_redaction)
    /// or cleared with `cancel_pending_redaction`.
    /// This is the §4.1 leak-guard the eager collapse did not need. The complete
    /// refused-while-staged set (`Pass 250.2` + `Pass 250.3`):
    ///
    /// | verb | refusal |
    /// |---|---|
    /// | `to_incremental_bytes` | `WriteError::RedactionPending` — would leak via `/Prev` |
    /// | `to_full_bytes` | `WriteError::RedactionPending` — would emit the marks with content intact |
    /// | `set_encryption` | `EncryptError::RedactionPending` — would encrypt the un-redacted content |
    /// | `set_permissions` | `EncryptError::RedactionPending` — re-key re-serialises the un-redacted session |
    /// | `remove_encryption` | `EncryptError::RedactionPending` — full rewrite of the un-redacted session |
    ///
    /// The ONLY document-writing verb that succeeds while staged is
    /// `save_applying_redaction`, which performs the removal first. Any future
    /// whole-document writer MUST join this table.
    ///
    /// # What it returns
    ///
    /// A PREVIEW [`RedactionReport`](RedactionReport) — computed
    /// by running the removal over the current state and discarding the bytes —
    /// so a shell can disclose what *would* be removed before the operator
    /// commits. The actual removal at save re-runs over the then-current state,
    /// so if the operator edits in between, the saved result reflects the edits
    /// (and a shell re-verifies absence against the SAVED bytes, as always).
    ///
    /// # Errors
    ///
    /// The same [`RedactError`](RedactError) set as
    /// [`apply_redactions`](Self::apply_redactions); on any error the pending
    /// flag is NOT set, so a failed staging leaves an ordinary session.
    pub fn apply_redactions_deferred(&mut self) -> Result<RedactionReport, RedactError> {
        let this = &mut *self.session;
        // Run the removal now only to produce the disclosure preview; discard
        // the bytes. The flag is set only after this succeeds, so a failure
        // (no marks, hybrid base, undestroyable image) leaves the session
        // ordinary and saveable.
        let (_bytes, report) = this.redact_current_state(&SaveOptions::default())?;
        this.defer_redaction();
        Ok(report)
    }
}
