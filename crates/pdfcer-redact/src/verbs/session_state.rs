//! Full-revision serialisations of a session's current state that the
//! redaction and purge paths need.
//!
//! Neither refuses on a pending redaction: that guard belongs to the session
//! wrapper, because the first runs precisely while one is pending.

use pdfcer_model::document::Document;
use pdfcer_model::writer::{SaveOptions, SaveReport, WriteError, save_full};
use pdfcer_session::save::save_dirty_set;
use pdfcer_session::session::SessionCore;

use crate::{
    ContainerDecomposition, RedactError, RedactOptions, RedactionReport, apply_redactions_with,
    decompose_object_stream_containers,
};

/// One full rewrite of the session as it stands, with every object-stream
/// container holding an edited or removed object dropped
/// ([`decompose_object_stream_containers`]).
///
/// # Errors
///
/// As [`save_full`].
pub fn full_bytes_decomposing_containers(
    core: &SessionCore,
    options: &SaveOptions,
) -> Result<(Vec<u8>, SaveReport, ContainerDecomposition), WriteError> {
    let mut dirty = save_dirty_set(core, options.edited_stream_compression);
    let decomposition = decompose_object_stream_containers(&core.base, &mut dirty);
    // bypass-exempt: serialises the session's own dirty set (called only from
    // EditSession's redaction and purge wrappers), so nothing skips the session.
    let (bytes, report) = save_full(&core.base, &dirty, options)?;
    Ok((bytes, report, decomposition))
}

/// Serialise the session as one complete revision (carrying the `/Redact`
/// marks and every other pending edit), reload it so the marks are document
/// state, and run the redaction removal over it.
///
/// # Errors
///
/// [`RedactError::Write`] or [`RedactError::Reload`] for the round trip, else
/// [`apply_redactions_with`]'s.
pub fn redact_current_state(
    core: &SessionCore,
    options: &SaveOptions,
    redact: &RedactOptions,
) -> Result<(Vec<u8>, RedactionReport), RedactError> {
    let identity = SaveOptions::identity();
    // bypass-exempt: serialises the session's own dirty set for redaction's
    // forced full rewrite; called only from EditSession's redaction wrapper.
    let (full, _) = save_full(
        &core.base,
        &save_dirty_set(core, identity.edited_stream_compression),
        &identity,
    )
    .map_err(RedactError::Write)?;
    let doc = Document::from_bytes(full).map_err(RedactError::Reload)?;
    apply_redactions_with(&doc, options, redact)
}
