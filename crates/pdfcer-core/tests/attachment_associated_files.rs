//! Detaching a file the catalog's `/AF` array lists (ISO 32000-2 §14.13.3)
//! takes its reference out of that array in the same undo entry, so the
//! array never points at a freed file specification.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_attach::list_attachments;
use pdfcer_core::edit::EditSession;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::writer::{SaveOptions, save_full};
use std::path::Path;

fn session(name: &str) -> EditSession {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/attachments")
        .join(name);
    EditSession::new(Document::load(&path).expect("load fixture"))
}

/// The file specifications the catalog's `/AF` lists, `None` without the key.
fn associated(s: &EditSession) -> Option<Vec<ObjId>> {
    let graph = s.graph();
    let catalog = graph.catalog_dict().expect("catalog");
    let Object::Array(items) = graph.resolve(catalog.get(b"AF")?) else {
        panic!("/AF is an array");
    };
    Some(
        items
            .iter()
            .map(|item| match item {
                Object::Reference(id) => *id,
                other => panic!("/AF element {other:?}"),
            })
            .collect(),
    )
}

fn names(s: &EditSession) -> Vec<String> {
    list_attachments(&s.graph())
        .into_iter()
        .map(|a| a.name)
        .collect()
}

fn listed_file_leaves_the_array(fixture: &str) {
    let mut s = session(fixture);
    let before = associated(&s).expect("/AF");
    assert_eq!(before.len(), 2);

    let clip = s
        .attachments_mut()
        .cut_attachment(b"listed-a.txt")
        .expect("cut");
    assert_eq!(clip.bytes, b"bytes of listed-a.txt\n");
    assert_eq!(names(&s), ["listed-b.txt", "unlisted.txt"]);
    assert_eq!(associated(&s), Some(before.get(1..).unwrap().to_vec()));
    assert_eq!(s.history().undo_depth(), 1, "ONE undo entry");

    s.attachments_mut()
        .detach_file(b"listed-b.txt")
        .expect("detach");
    assert_eq!(associated(&s), None, "an emptied /AF is removed");
    assert_eq!(names(&s), ["unlisted.txt"]);

    s.history_mut().undo().expect("undo the detach");
    assert_eq!(associated(&s), Some(before.get(1..).unwrap().to_vec()));
    s.history_mut().undo().expect("undo the cut");
    assert_eq!(associated(&s), Some(before));
    assert_eq!(names(&s).len(), 3);
    assert!(
        s.revision().dirty_set().is_empty(),
        "undone to the opened file"
    );
}

#[test]
fn detaching_a_listed_file_drops_it_from_a_direct_af_array() {
    listed_file_leaves_the_array("catalog-af.pdf");
}

#[test]
fn detaching_a_listed_file_drops_it_from_an_indirect_af_array() {
    listed_file_leaves_the_array("catalog-af-indirect.pdf");
}

#[test]
fn detaching_an_unlisted_file_leaves_af_alone() {
    for fixture in ["catalog-af.pdf", "catalog-af-indirect.pdf"] {
        let mut s = session(fixture);
        let before = associated(&s);
        s.attachments_mut()
            .detach_file(b"unlisted.txt")
            .expect("detach");
        assert_eq!(associated(&s), before, "{fixture}");
        assert_eq!(names(&s), ["listed-a.txt", "listed-b.txt"], "{fixture}");
    }
}

#[test]
fn copying_a_listed_file_changes_nothing() {
    let s = session("catalog-af.pdf");
    let clip = s
        .attachments()
        .copy_attachment(b"listed-a.txt")
        .expect("copy");
    assert_eq!(clip.bytes, b"bytes of listed-a.txt\n");
    assert_eq!(associated(&s).map(|a| a.len()), Some(2));
    assert_eq!(s.history().undo_depth(), 0);
}

/// The saved file carries the shortened array, and nothing in it points at
/// the freed file specification.
#[test]
fn the_saved_file_has_no_reference_to_the_freed_specification() {
    for fixture in ["catalog-af.pdf", "catalog-af-indirect.pdf"] {
        let mut s = session(fixture);
        let before = associated(&s).expect("/AF");
        s.attachments_mut()
            .detach_file(b"listed-a.txt")
            .expect("detach");
        let (saved, _) = save_full(
            s.document(),
            &s.revision().dirty_set(),
            &SaveOptions::identity(),
        )
        .expect("save");
        let reopened = EditSession::new(Document::from_bytes(saved).expect("reparse"));
        assert_eq!(
            associated(&reopened),
            Some(before.get(1..).unwrap().to_vec()),
            "{fixture}"
        );
        assert_eq!(names(&reopened), ["listed-b.txt", "unlisted.txt"]);
    }
}
