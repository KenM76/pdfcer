//! The scan must not panic on hostile input: truncated files, a cyclic page
//! or field tree, and an absurd count of revision markers.

use pdfcer_model::document::Document;
use pdfcer_password_history::{MAX_REVISIONS, revision_ends, scan_stored_password_values};

fn open(bytes: Vec<u8>) -> Result<Document, pdfcer_model::document::DocError> {
    Document::from_bytes(bytes)
}

const CYCLIC: &[u8] = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [3 0 R] >> >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [2 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /FT /Tx /Ff 8192 /T (p) /V (x) /Kids [3 0 R] /Parent 3 0 R >>\nendobj\ntrailer\n<< /Root 1 0 R /Size 4 >>\nstartxref\n0\n%%EOF\n";

#[test]
fn truncated_prefixes_never_panic() {
    for n in 0..CYCLIC.len() {
        let scan = scan_stored_password_values(CYCLIC.get(..n).unwrap_or(&[]), open);
        assert!(scan.revisions >= 1);
    }
}

#[test]
fn a_cyclic_field_tree_terminates() {
    let scan = scan_stored_password_values(CYCLIC, open);
    assert!(scan.revisions >= 1);
}

#[test]
fn an_oversized_revision_count_is_bounded_and_disclosed() {
    let flood = b"%%EOF\n".repeat(MAX_REVISIONS * 4);
    let scan = scan_stored_password_values(&flood, open);
    assert_eq!(scan.revisions, MAX_REVISIONS * 4);
    assert!(scan.unreadable_revisions >= MAX_REVISIONS * 3);
    assert_eq!(revision_ends(&flood).len(), MAX_REVISIONS * 4);
}

#[test]
fn garbage_and_empty_input_never_panic() {
    assert_eq!(scan_stored_password_values(b"", open).revisions, 1);
    let noise: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 24) as u8)
        .collect();
    let _ = scan_stored_password_values(&noise, open);
}
