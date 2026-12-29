//! An attachment encrypted under `/EFF` while the pages are not (ISO 32000-1
//! §7.6.5) lists as locked and refuses extraction until the password is given.

use pdfcer_attach::{AttachmentError, extract_attachment, list_attachments};
use pdfcer_model::crypto::test_support::{ATTACHMENT, Shape, attachments_only_pdf};
use pdfcer_model::document::Document;

fn open(shape: Shape, password: Option<&[u8]>) -> Document {
    Document::from_bytes_with_password(attachments_only_pdf(b"pw", shape).unwrap(), password)
        .unwrap()
}

#[test]
fn locked_attachment_lists_and_refuses_extraction() {
    for shape in [Shape::EffExplicitCrypt, Shape::EffOnly] {
        let doc = open(shape, None);
        let items = list_attachments(&doc);
        assert_eq!(items.len(), 1, "{shape:?}");
        assert_eq!(items[0].name, "a.txt");
        assert!(items[0].locked, "{shape:?}");
        let err = extract_attachment(&doc.view(), &items[0]).unwrap_err();
        assert!(
            matches!(err, AttachmentError::Locked(_)),
            "{shape:?}: {err:?}"
        );
    }
}

#[test]
fn password_unlocks_extraction() {
    for shape in [Shape::EffExplicitCrypt, Shape::EffOnly] {
        let doc = open(shape, Some(b"pw"));
        let items = list_attachments(&doc);
        assert!(!items[0].locked, "{shape:?}");
        let got = extract_attachment(&doc.view(), &items[0]).unwrap();
        assert_eq!(got.data, ATTACHMENT, "{shape:?}");
    }
}
