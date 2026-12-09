//! Content streams shared between pages.

use super::*;

#[test]
fn redacting_one_page_leaves_a_page_sharing_its_content_stream_alone() {
    let pdf = shared_contents_pdf("4 0 R", "4 0 R", &[1]);
    let doc = Document::from_bytes(pdf).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    let out = Document::from_bytes(out).unwrap();
    let p1 = page_content(&out, 0);
    let p2 = page_content(&out, 1);
    assert!(
        !contains(&p1, b"SECRET"),
        "{}",
        String::from_utf8_lossy(&p1)
    );
    assert!(
        contains(&p2, b"(SECRET PUBLIC)"),
        "{}",
        String::from_utf8_lossy(&p2)
    );
    assert_eq!(report.content_streams_decoupled, 1);
}

#[test]
fn a_shared_trailing_stream_is_not_emptied_under_the_other_page() {
    let pdf = shared_contents_pdf("[4 0 R 6 0 R]", "6 0 R", &[1]);
    let doc = Document::from_bytes(pdf).unwrap();
    let (out, _) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    let out = Document::from_bytes(out).unwrap();
    let p1 = page_content(&out, 0);
    assert!(!contains(&p1, b"SECRET") && contains(&p1, b"HEADER"));
    assert!(contains(&page_content(&out, 1), b"(HEADER)"));
}

#[test]
fn a_stream_shared_only_by_redacted_pages_leaves_no_copy_of_the_text() {
    let pdf = shared_contents_pdf("4 0 R", "4 0 R", &[1, 2]);
    let doc = Document::from_bytes(pdf).unwrap();
    let (bytes, _) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    let out = Document::from_bytes(bytes.clone()).unwrap();
    for i in 0..2 {
        let c = page_content(&out, i);
        assert!(!contains(&c, b"SECRET") && contains(&c, b"PUBLIC"));
    }
    assert!(
        !contains(&bytes, b"SECRET"),
        "no orphaned original survives"
    );
}
