//! Saving: the dirty set and the incremental and full byte emitters.

use super::*;

impl EditSession {
    /// Save an incremental update (§7.5.6) and return the bytes.
    ///
    /// pdfcer's default save mode. The dirty set is computed at save time
    /// from the current state (module docs), by
    /// [`pdfcer_session::save::to_incremental_bytes`].
    ///
    /// ⚠️ Incremental save **structurally preserves superseded content**
    /// (`ARCHITECTURE.md` §5.2): the old bytes of every replaced object
    /// stay in the file by construction. Any operation whose contract is
    /// *removal* must use [`EditSession::to_full_bytes`] instead — and
    /// must read that method's note about compressed objects.
    ///
    /// # Errors
    ///
    /// [`WriteError`].
    pub fn to_incremental_bytes(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), WriteError> {
        // A deferred redaction (Pass 250.2) leaves un-redacted content live in
        // the session; an incremental save would append a delta over it and
        // leak via /Prev. Refuse until the redaction is applied or cancelled.
        if self.redaction_pending {
            return Err(WriteError::RedactionPending);
        }
        pdfcer_session::save::to_incremental_bytes(&self.core, options)
    }

    /// Rewrite the whole document as one revision, applying the current
    /// edits, and return the bytes.
    ///
    /// ⚠️ Destroys every existing digital signature (§12.8.1), and does
    /// **not** by itself remove the superseded value of a compressed
    /// object that an edit promoted out of its object stream — see
    /// `pdfcer_model::writer::save`'s "Promotion, and the stale copy it leaves".
    ///
    /// # Errors
    ///
    /// [`WriteError`]. A hybrid-reference input is **rewritten as a hybrid**
    /// since `Pass 281.0`; it refuses only when its `/XRefStm` could not be
    /// parsed, because then which objects are hidden is unknown.
    pub fn to_full_bytes(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport), WriteError> {
        // A deferred redaction (Pass 250.2) is not applied by a plain full
        // rewrite: this path would emit the /Redact marks with the content
        // still present (an UNAPPLIED redaction — a footgun, though not a leak).
        // Refuse and direct the caller to `save_applying_redaction`.
        if self.redaction_pending {
            return Err(WriteError::RedactionPending);
        }
        pdfcer_session::save::to_full_bytes(&self.core, options)
    }
}

/// Serialise the current session to one full revision, reload it, and run
/// the redaction removal over it — the non-mutating core shared by the
/// eager [`apply_redactions`](EditSession::apply_redactions), the deferred
/// [`apply_redactions_deferred`](EditSession::apply_redactions_deferred) preview,
/// and [`save_applying_redaction`](EditSession::save_applying_redaction).
///
/// It serialises via [`pdfcer_model::writer::save_full`] **directly**, NOT via
/// [`to_full_bytes`](EditSession::to_full_bytes): the latter now refuses when a
/// redaction is pending, and this helper must run precisely then.
pub(super) fn redact_current_state(
    session: &EditSession,
    options: &SaveOptions,
) -> Result<(Vec<u8>, pdfcer_redact::RedactionReport), pdfcer_redact::RedactError> {
    pdfcer_redact::verbs::session_state::redact_current_state(
        &session.core,
        options,
        &session.redact_options,
    )
}

impl Revision<'_> {
    /// Compute the dirty set: **what currently differs from the base
    /// revision**, right now, at save time.
    ///
    /// This is the function §11.1 is about, computed by
    /// [`pdfcer_session::save::dirty_set`]. It never consults the undo
    /// history; it compares values. An object edited and then undone
    /// holds a value equal to the base's and is skipped, so it does not
    /// appear in the update section — which is what makes
    /// *edit → undo → save* produce a byte-identical file.
    ///
    /// Equality uses `Object`'s derived `PartialEq`, and that is correct
    /// **here specifically**: both sides come from the same retained
    /// buffer, so a `Stream`'s `ByteSpan` is comparable rather than
    /// misleading (see [`pdfcer_model::object::equivalent_across_buffers`] for
    /// the cross-buffer case, which this is not).
    #[must_use]
    pub fn dirty_set(&self) -> DirtySet {
        pdfcer_session::save::dirty_set(&self.session.core)
    }
    /// [`EditSession::to_full_bytes`], also dropping every §7.5.7 object stream that
    /// holds an edited or removed object and promoting its other objects to
    /// file level.
    ///
    /// An ordinary full rewrite copies object streams verbatim, so the
    /// previous value of an edited compressed object survives inside its old
    /// container. Use this when that value must not survive — after
    /// [`FormsMut::purge_password_values`](pdfcer_forms::verbs::form_handle::FormsMut::purge_password_values). Objects in untouched containers are
    /// still copied byte-identical.
    ///
    /// # Errors
    ///
    /// As [`EditSession::to_full_bytes`].
    pub fn to_full_bytes_decomposing_containers(
        &self,
        options: &SaveOptions,
    ) -> Result<(Vec<u8>, SaveReport, ContainerDecomposition), WriteError> {
        if self.session.redaction_pending {
            return Err(WriteError::RedactionPending);
        }
        pdfcer_redact::verbs::session_state::full_bytes_decomposing_containers(
            &self.session.core,
            options,
        )
    }
}
