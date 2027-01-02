//! What the attachment verbs report: where a detached file still is, which
//! file an attach replaced, and the query that says so beforehand.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::attachment_fixture_tests::{
    FILE, PAYLOAD, SPEC, attached, listed, on_pages, saved_holds, session,
};
use pdfcer_attach::AttachmentClip;
use pdfcer_attach::doc_metadata::{MetadataKind, MetadataRemoveOptions};
use pdfcer_attach::verbs::{AttachFileOptions, AttachOutcome, StillInDocument};
use pdfcer_core::edit::{EditSession, EncryptionSettings};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::document::Document;
use pdfcer_model::writer::SaveOptions;

/// A page whose file attachment annotation uses file specification 6.
const ANNOTATION: &str = "/Annots [<< /Type /Annot /Subtype /FileAttachment \
                          /Rect [1 1 9 9] /FS 6 0 R >>]";

fn detach(s: &mut EditSession) -> Option<StillInDocument> {
    s.attachments_mut()
        .detach_file_reporting(b"a.txt")
        .expect("detach")
        .still_in_document
}

fn attach(s: &mut EditSession, name: &str) -> AttachOutcome {
    s.attachments_mut()
        .attach_file_reporting(name, b"NEW", &AttachFileOptions::default())
        .expect("attach")
}

#[test]
fn a_freed_file_reports_nothing() {
    let mut s = session("(a.txt) 6 0 R", "/AF [6 0 R]", "", &[SPEC, FILE]);
    assert_eq!(detach(&mut s), None);
}

#[test]
fn a_detach_names_the_page_that_still_has_the_file() {
    let mut s = session("(a.txt) 6 0 R", "", ANNOTATION, &[SPEC, FILE]);
    let still = detach(&mut s).expect("still there");
    assert_eq!(still.pages, [0]);
    assert!(still.listed_as.is_empty() && !still.elsewhere, "{still:?}");
}

#[test]
fn a_cut_names_the_page_that_still_has_the_file() {
    let mut s = session("(a.txt) 6 0 R", "", ANNOTATION, &[SPEC, FILE]);
    let cut = s
        .attachments_mut()
        .cut_attachment_reporting(b"a.txt")
        .expect("cut");
    assert_eq!(cut.clip.bytes, PAYLOAD.as_bytes());
    assert_eq!(cut.still_in_document.expect("still there").pages, [0]);
}

#[test]
fn a_detach_names_the_entry_that_shares_the_bytes() {
    let other = (7, "<< /Type /Filespec /F (b.txt) /EF << /F 8 0 R >> >>");
    let mut s = session("(a.txt) 6 0 R (k) 7 0 R", "", "", &[SPEC, other, FILE]);
    let still = detach(&mut s).expect("still there");
    assert_eq!(still.listed_as, ["b.txt"]);
    assert!(still.pages.is_empty() && !still.elsewhere, "{still:?}");
}

#[test]
fn a_use_that_is_no_attachment_is_reported_as_elsewhere() {
    let mut s = session("(a.txt) 6 0 R", "", "/AF [6 0 R]", &[SPEC, FILE]);
    let still = detach(&mut s).expect("still there");
    assert!(still.elsewhere);
    assert!(still.pages.is_empty() && still.listed_as.is_empty());
}

#[test]
fn an_associated_files_array_shared_with_a_page_keeps_the_pages_file() {
    let mut s = session(
        "(a.txt) 6 0 R",
        "/AF 9 0 R",
        "/AF 9 0 R",
        &[SPEC, FILE, (9, "[6 0 R]")],
    );
    assert!(detach(&mut s).expect("still there").elsewhere);
    assert!(saved_holds(&s, "[6 0 R]"), "the page's array is not edited");
    assert!(saved_holds(&s, PAYLOAD));
}

/// The query answers what the attach then reports, whatever the keys are.
#[test]
fn the_query_agrees_with_the_attach() {
    let report = (
        7,
        "<< /Type /Filespec /F (report.pdf) /EF << /F 9 0 R >> >>",
    );
    let objects = [SPEC, report, FILE, (9, "STREAM:REPORT-NINE")];
    for (name, replaces) in [
        ("a.txt", Some("zz")),
        ("report.pdf", Some("a.txt")),
        ("zz", None),
        ("new.txt", None),
    ] {
        let mut s = session("(a.txt) 7 0 R (zz) 6 0 R", "", "", &objects);
        let asked = s.attachments().would_replace(name);
        let outcome = attach(&mut s, name);
        assert_eq!(asked, outcome.replaced, "{name}");
        assert_eq!(asked.is_some(), replaces.is_some(), "{name}");
        if let Some(key) = replaces {
            assert_eq!(outcome.tree_key, key.as_bytes(), "the key is kept");
        }
        let key = String::from_utf8(outcome.tree_key).unwrap();
        let rows = listed(&s);
        let (_, shown, bytes) = rows.iter().find(|(k, ..)| *k == key).expect("filed");
        assert_eq!(
            (shown.as_str(), bytes.as_deref()),
            (name, Some(&b"NEW"[..]))
        );
        assert_eq!(rows.len(), if replaces.is_some() { 2 } else { 3 });
    }
}

#[test]
fn a_paste_replaces_by_shown_name_and_reports_where_the_old_file_still_is() {
    let mut s = session("(k) 6 0 R", "", ANNOTATION, &[SPEC, FILE]);
    let mut from = session("(a.txt) 6 0 R", "", "", &[SPEC, (8, "STREAM:PASTED")]);
    let clip: AttachmentClip = from.attachments_mut().cut_attachment(b"a.txt").unwrap();
    let outcome = s
        .attachments_mut()
        .paste_attachment_reporting(&clip)
        .unwrap();
    assert_eq!(outcome.replaced.expect("replaced").name, "a.txt");
    let still = outcome.replaced_still_in_document.expect("still there");
    assert_eq!(still.pages, [0]);
    assert_eq!(
        listed(&s),
        [("k".into(), "a.txt".into(), Some(b"PASTED".to_vec()))]
    );
    assert_eq!(on_pages(&s), [Some(PAYLOAD.as_bytes().to_vec())]);
}

/// The document with an annotation on the attached file, encrypted and
/// opened with its user password.
fn encrypted() -> EditSession {
    let plain = attached("(a.txt) 6 0 R", "", ANNOTATION, &[SPEC, FILE]);
    let mut settings = EncryptionSettings::new(b"user".to_vec(), b"owner".to_vec());
    settings.permissions = vec![PermissionBit::Annotate, PermissionBit::ModifyContents];
    let locked = EditSession::new(Document::from_bytes(plain).unwrap())
        .output()
        .set_encryption(&settings, &SaveOptions::identity())
        .unwrap()
        .0;
    EditSession::new(Document::from_bytes_with_password(locked, Some(b"user")).expect("opens"))
}

#[test]
fn an_encrypted_document_keeps_a_shared_file_through_a_save() {
    let mut s = encrypted();
    assert_eq!(detach(&mut s).expect("still there").pages, [0]);
    assert_eq!(attach(&mut s, "b.txt").replaced, None);
    let (saved, _) = s.to_incremental_bytes(&SaveOptions::identity()).unwrap();
    let reopened = EditSession::new(
        Document::from_bytes_with_password(saved, Some(b"user")).expect("reopens"),
    );
    assert_eq!(on_pages(&reopened), [Some(PAYLOAD.as_bytes().to_vec())]);
    assert_eq!(
        listed(&reopened),
        [("b.txt".into(), "b.txt".into(), Some(b"NEW".to_vec()))]
    );
}

/// Removing hidden information takes the file's data, whatever else uses it.
#[test]
fn removing_hidden_information_takes_a_shared_file_too() {
    for (catalog, page) in [
        ("", ANNOTATION),
        ("/AF [6 0 R]", "/AF [6 0 R]"),
        ("/AF 9 0 R", "/AF 9 0 R"),
    ] {
        let objects = [SPEC, FILE, (9, "[6 0 R]")];
        let mut s = session("(a.txt) 6 0 R", catalog, page, &objects);
        let ids: Vec<_> = s
            .redaction()
            .metadata_inventory()
            .items
            .into_iter()
            .filter(|item| item.kind == MetadataKind::Attachment)
            .map(|item| item.id)
            .collect();
        assert_eq!(ids.len(), 1);
        let report = s
            .redaction_mut()
            .remove_metadata(&ids, &MetadataRemoveOptions::default())
            .unwrap();
        assert!(report.not_removed.is_empty(), "{:?}", report.not_removed);
        assert!(listed(&s).is_empty());
        assert!(!saved_holds(&s, PAYLOAD), "the bytes are gone");
    }
}
