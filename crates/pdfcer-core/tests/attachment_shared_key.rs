//! Copy, cut and detach address a document-level attachment by its name-tree
//! key, and refuse a key that two entries carry.
//!
//! ISO 32000-1 §7.9.6 gives no rule for a repeated key, so choosing either
//! entry would be a guess: a copy could carry the wrong file, and a removal
//! would drop both entries while freeing one file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_attach::verbs::AttachmentKeyRefusal;
use pdfcer_attach::{Attachment, attachment_bytes, list_attachments};
use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_model::document::Document;
use std::path::Path;

fn session(name: &str) -> EditSession {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/attachments")
        .join(name);
    EditSession::new(Document::load(&path).expect("load fixture"))
}

/// Every listed attachment's display name and decoded bytes, in list order.
fn contents(s: &EditSession) -> Vec<(String, Vec<u8>)> {
    let view = s.view();
    list_attachments(&s.graph())
        .iter()
        .map(|a: &Attachment| {
            (
                a.name.clone(),
                attachment_bytes(&view, a).expect("readable"),
            )
        })
        .collect()
}

fn shared() -> EditError {
    EditError::AttachmentKey(AttachmentKeyRefusal::SharedTreeKey)
}

/// The refusal staged nothing: same files, no undo entry, nothing to save.
fn assert_untouched(s: &EditSession, before: &[(String, Vec<u8>)]) {
    assert_eq!(contents(s), before, "every file still reads its own bytes");
    assert_eq!(s.history().undo_depth(), 0, "nothing on the undo stack");
    assert!(s.revision().dirty_set().is_empty(), "nothing to save");
}

#[test]
fn copying_a_shared_key_is_refused_and_leaves_the_document_alone() {
    let s = session("duplicate-tree-key.pdf");
    let before = contents(&s);
    assert_eq!(before.len(), 3);

    let err = s.attachments().copy_attachment(b"dup.txt").unwrap_err();
    assert_eq!(err.to_string(), shared().to_string());
    assert!(matches!(
        err,
        EditError::AttachmentKey(AttachmentKeyRefusal::SharedTreeKey)
    ));
    assert_untouched(&s, &before);
}

#[test]
fn cutting_a_shared_key_is_refused_and_removes_nothing() {
    let mut s = session("duplicate-tree-key.pdf");
    let before = contents(&s);

    let err = s.attachments_mut().cut_attachment(b"dup.txt").unwrap_err();
    assert!(
        matches!(
            err,
            EditError::AttachmentKey(AttachmentKeyRefusal::SharedTreeKey)
        ),
        "{err}"
    );
    assert_untouched(&s, &before);
}

#[test]
fn detaching_a_shared_key_is_refused_and_removes_nothing() {
    let mut s = session("duplicate-tree-key.pdf");
    let before = contents(&s);

    let err = s.attachments_mut().detach_file(b"dup.txt").unwrap_err();
    assert!(
        matches!(
            err,
            EditError::AttachmentKey(AttachmentKeyRefusal::SharedTreeKey)
        ),
        "{err}"
    );
    assert_untouched(&s, &before);
}

#[test]
fn a_unique_key_still_copies_and_cuts_beside_a_shared_one() {
    let mut s = session("duplicate-tree-key.pdf");
    let before = contents(&s);

    let clip = s
        .attachments()
        .copy_attachment(b"unique.txt")
        .expect("copy");
    assert_eq!(clip.bytes, b"only one\n");

    let cut = s
        .attachments_mut()
        .cut_attachment(b"unique.txt")
        .expect("cut");
    assert_eq!(cut.bytes, b"only one\n");
    assert_eq!(s.history().undo_depth(), 1, "ONE undo entry");
    assert_eq!(
        contents(&s),
        before.get(..2).expect("the two shared entries"),
        "the shared entries are untouched"
    );

    s.history_mut().undo().expect("undo");
    assert_eq!(contents(&s), before);
}

/// The key is the name tree's, not the file specification's `/UF` or `/F`:
/// `doc-level-unicode-name.pdf` spells all three differently.
#[test]
fn copy_and_cut_take_the_tree_key_and_not_the_file_name() {
    let mut s = session("doc-level-unicode-name.pdf");
    let listed = list_attachments(&s.graph());
    let only = listed.first().expect("one attachment");
    let name_bytes = only.name_bytes.clone();
    assert_ne!(name_bytes, b"tree-key-differs.txt");
    let bytes = attachment_bytes(&s.view(), only).expect("readable");

    let clip = s
        .attachments()
        .copy_attachment(b"tree-key-differs.txt")
        .expect("copy by tree key");
    assert_eq!(clip.bytes, bytes);
    assert!(matches!(
        s.attachments().copy_attachment(&name_bytes),
        Err(EditError::AttachmentNotFound)
    ));

    let cut = s
        .attachments_mut()
        .cut_attachment(b"tree-key-differs.txt")
        .expect("cut by tree key");
    assert_eq!(cut.bytes, bytes);
    assert!(list_attachments(&s.graph()).is_empty());
}
