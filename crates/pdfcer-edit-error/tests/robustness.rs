//! `EditError` messages are non-empty and conversions never panic.

use pdfcer_edit_error::EditError;

#[test]
fn display_is_nonempty_and_clone_equal_text() {
    let e = EditError::from(pdfcer_model::page_tree::PageTreeError::NoPageTreeRoot);
    let text = e.to_string();
    assert!(!text.is_empty());
    assert_eq!(text, e.clone().to_string());
}
