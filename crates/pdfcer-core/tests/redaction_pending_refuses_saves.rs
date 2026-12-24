//! A pending (deferred) redaction refuses every save path that would write the
//! un-redacted content, and the refusal lifts when the redaction is cancelled.
//!
//! The three paths are the incremental save, the full rewrite and the
//! container-decomposing rewrite. Each has its own guard in `EditSession`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use pdfcer_core::document::Document;
use pdfcer_core::edit::EditSession;
use pdfcer_core::writer::{SaveOptions, WriteError};

fn pending_session() -> EditSession {
    let doc = Document::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/synthetic/hello.pdf"),
    )
    .expect("load hello.pdf");
    let mut s = EditSession::new(doc);
    let marked = s
        .redaction_mut()
        .mark_redactions_by_search("Hello", false)
        .expect("mark");
    assert!(!marked.is_empty());
    s.redaction_mut()
        .apply_redactions_deferred()
        .expect("stage");
    assert!(s.redaction().has_pending_redaction());
    s
}

#[test]
fn all_three_save_paths_refuse_while_a_redaction_is_pending() {
    let s = pending_session();
    let o = SaveOptions::default();
    assert!(matches!(
        s.to_incremental_bytes(&o),
        Err(WriteError::RedactionPending)
    ));
    assert!(matches!(
        s.to_full_bytes(&o),
        Err(WriteError::RedactionPending)
    ));
    assert!(matches!(
        s.to_full_bytes_decomposing_containers(&o),
        Err(WriteError::RedactionPending)
    ));
}

#[test]
fn cancelling_the_pending_redaction_lifts_all_three_refusals() {
    let mut s = pending_session();
    s.redaction_mut().cancel_pending_redaction();
    let o = SaveOptions::default();
    assert!(s.to_incremental_bytes(&o).is_ok());
    assert!(s.to_full_bytes(&o).is_ok());
    assert!(s.to_full_bytes_decomposing_containers(&o).is_ok());
}
