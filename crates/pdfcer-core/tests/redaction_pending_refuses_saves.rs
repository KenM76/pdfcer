//! A pending (deferred) redaction refuses every save path that would write the
//! un-redacted content, and the refusal lifts when the redaction is cancelled.
//!
//! The paths are the incremental save, the full rewrite, the
//! container-decomposing rewrite, the optimized save and both print-ready
//! copies. Each reaches a guard from `EditSession`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use std::collections::BTreeSet;

use pdfcer_core::edit::{EditSession, PrintReadyError};
use pdfcer_core::optimize::OptimizeSettings;
use pdfcer_forms::annot_author::FreeTextC;
use pdfcer_model::document::Document;
use pdfcer_model::writer::{RebuildOptions, SaveOptions, WriteError};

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
fn the_three_write_paths_refuse_while_a_redaction_is_pending() {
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
        s.revision().to_full_bytes_decomposing_containers(&o),
        Err(WriteError::RedactionPending)
    ));
}

#[test]
fn the_optimized_save_refuses_while_a_redaction_is_pending() {
    let s = pending_session();
    let plan = s
        .output()
        .optimize()
        .plan_optimize(&OptimizeSettings::new())
        .unwrap();
    let saved = s.output().optimize().save_optimized(
        &plan,
        &SaveOptions::default(),
        &RebuildOptions::none(),
    );
    assert!(matches!(saved, Err(WriteError::RedactionPending)));
}

#[test]
fn both_print_ready_copies_refuse_while_a_redaction_is_pending() {
    let s = pending_session();
    assert!(matches!(
        s.output().to_print_ready_bytes(FreeTextC::default()),
        Err(PrintReadyError::Write(WriteError::RedactionPending))
    ));
    assert!(matches!(
        s.output()
            .to_print_ready_bytes_with_layers(FreeTextC::default(), &BTreeSet::new()),
        Err(PrintReadyError::Write(WriteError::RedactionPending))
    ));
}

#[test]
fn cancelling_the_pending_redaction_lifts_every_refusal() {
    let mut s = pending_session();
    s.redaction_mut().cancel_pending_redaction();
    let o = SaveOptions::default();
    assert!(s.to_incremental_bytes(&o).is_ok());
    assert!(s.to_full_bytes(&o).is_ok());
    assert!(
        s.revision()
            .to_full_bytes_decomposing_containers(&o)
            .is_ok()
    );
    let plan = s
        .output()
        .optimize()
        .plan_optimize(&OptimizeSettings::new())
        .unwrap();
    assert!(
        s.output()
            .optimize()
            .save_optimized(&plan, &o, &RebuildOptions::none())
            .is_ok()
    );
    assert!(
        s.output()
            .to_print_ready_bytes(FreeTextC::default())
            .is_ok()
    );
}
