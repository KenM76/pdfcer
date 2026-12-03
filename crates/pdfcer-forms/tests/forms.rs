//! Façade-free tests: the forms crate alone, no pdfcer-core.

use pdfcer_forms::forms::parse_acroform;
use pdfcer_model::document::Document;

#[test]
fn a_document_without_an_acroform_has_no_form() {
    let doc =
        Document::from_bytes(include_bytes!("../../../fixtures/synthetic/hello.pdf").to_vec())
            .expect("the hello fixture opens");
    assert!(parse_acroform(&doc).is_none());
}
