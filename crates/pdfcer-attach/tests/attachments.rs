//! pdfcer-attach driven on its own, without the core façade: listing and
//! extracting from the synthetic attachment fixtures.

use pdfcer_attach::{
    DeclaredSizeCheck, NameHazard, attachment_bytes, list_attachments, sanitize_attachment_name,
};
use pdfcer_model::document::Document;

fn load(name: &str) -> Document {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/attachments")
        .join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    Document::from_bytes(bytes).unwrap_or_else(|e| panic!("parse {name}: {e}"))
}

#[test]
fn every_listed_stream_reads_back_at_its_verified_size() {
    for name in [
        "doc-level-simple.pdf",
        "both-kinds.pdf",
        "flate-size-truth.pdf",
    ] {
        let doc = load(name);
        let view = doc.view();
        let found = list_attachments(&doc);
        assert!(!found.is_empty(), "{name}: nothing listed");
        for a in &found {
            let bytes = attachment_bytes(&view, a);
            assert_eq!(
                bytes.is_some(),
                a.stream_id.is_some(),
                "{name}: {:?}",
                a.name
            );
            if let (Some(b), DeclaredSizeCheck::Agrees { .. }) = (&bytes, &a.size_check) {
                assert_eq!(u64::try_from(b.len()).ok(), a.declared_size, "{name}");
            }
        }
    }
}

#[test]
fn a_traversal_name_is_neutralised() {
    let safe = sanitize_attachment_name("../../etc/passwd");
    assert!(safe.changed, "{safe:?}");
    assert!(
        !safe.value.contains('/') && !safe.value.contains(".."),
        "{safe:?}"
    );
    assert!(
        safe.hazards
            .iter()
            .any(|h| matches!(h, NameHazard::ParentTraversal | NameHazard::PathSeparator)),
        "{safe:?}"
    );
}
