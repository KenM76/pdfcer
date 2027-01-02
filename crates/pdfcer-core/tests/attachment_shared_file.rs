//! Removing a file from the attachment list keeps its data while anything
//! else in the document still uses it, and frees it otherwise.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::attachment_fixture_tests::{
    FILE, PAYLOAD, SPEC, listed, on_pages, saved_holds, session,
};
use pdfcer_core::edit::EditSession;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::ObjId;

/// A page whose file attachment annotation uses file specification 6.
const ANNOTATION: &str = "/Annots [<< /Type /Annot /Subtype /FileAttachment \
                          /Rect [1 1 9 9] /FS 6 0 R >>]";

fn payload() -> Option<Vec<u8>> {
    Some(PAYLOAD.as_bytes().to_vec())
}

/// `a.txt` left the list as one undo entry, and its bytes are still saved.
fn detached_but_kept(s: &mut EditSession) {
    let before = listed(s);
    s.attachments_mut().detach_file(b"a.txt").expect("detach");
    assert!(listed(s).iter().all(|(key, ..)| key != "a.txt"));
    assert!(saved_holds(s, PAYLOAD), "the shared bytes are kept");
    assert_eq!(s.history().undo_depth(), 1, "ONE undo entry");
    s.history_mut().undo().expect("undo");
    assert_eq!(listed(s), before, "undo puts the entry back");
    s.history_mut().redo().expect("redo");
}

#[test]
fn a_file_an_annotation_uses_still_reads_there_after_a_detach() {
    let mut s = session("(a.txt) 6 0 R", "", ANNOTATION, &[SPEC, FILE]);
    assert_eq!(on_pages(&s), [payload()]);
    detached_but_kept(&mut s);
    assert_eq!(on_pages(&s), [payload()]);
}

#[test]
fn a_file_an_annotation_uses_still_reads_there_after_a_cut() {
    let mut s = session("(a.txt) 6 0 R", "", ANNOTATION, &[SPEC, FILE]);
    let clip = s.attachments_mut().cut_attachment(b"a.txt").expect("cut");
    assert_eq!(Some(clip.bytes), payload());
    assert!(listed(&s).is_empty());
    assert_eq!(on_pages(&s), [payload()]);
    assert_eq!(s.history().undo_depth(), 1, "ONE undo entry");
    s.history_mut().undo().expect("undo");
    assert_eq!(listed(&s).len(), 1);
}

#[test]
fn a_stream_two_file_specifications_share_survives_detaching_one() {
    let mut s = session(
        "(a.txt) 6 0 R (b.txt) 7 0 R",
        "",
        "",
        &[
            SPEC,
            (7, "<< /Type /Filespec /F (b.txt) /EF << /F 8 0 R >> >>"),
            FILE,
        ],
    );
    detached_but_kept(&mut s);
    assert_eq!(listed(&s), [("b.txt".into(), "b.txt".into(), payload())]);
}

#[test]
fn a_file_listed_under_a_second_key_stays_listed_and_associated() {
    let mut s = session("(a.txt) 6 0 R (b) 6 0 R", "/AF [6 0 R]", "", &[SPEC, FILE]);
    detached_but_kept(&mut s);
    assert_eq!(listed(&s), [("b".into(), "a.txt".into(), payload())]);
    assert!(saved_holds(&s, "/AF"), "the listed file stays associated");
}

#[test]
fn a_file_a_page_is_associated_with_is_kept() {
    let mut s = session("(a.txt) 6 0 R", "", "/AF [6 0 R]", &[SPEC, FILE]);
    detached_but_kept(&mut s);
}

#[test]
fn an_inline_file_specification_keeps_the_stream_it_uses() {
    let page = "/Annots [<< /Type /Annot /Subtype /FileAttachment /Rect [1 1 9 9] \
                /FS << /Type /Filespec /F (c.txt) /EF << /F 8 0 R >> >> >>]";
    let mut s = session("(a.txt) 6 0 R", "", page, &[SPEC, FILE]);
    detached_but_kept(&mut s);
    assert_eq!(on_pages(&s), [payload()]);
}

#[test]
fn a_related_file_another_file_embeds_is_kept_and_an_unused_one_is_freed() {
    let related = "<< /Type /Filespec /F (a.txt) /EF << /F 10 0 R >> \
                   /RF << /F [(b) 8 0 R (c) 9 0 R] >> >>";
    let mut s = session(
        "(a.txt) 6 0 R (b.txt) 7 0 R",
        "",
        "",
        &[
            (6, related),
            (7, "<< /Type /Filespec /F (b.txt) /EF << /F 8 0 R >> >>"),
            FILE,
            (9, "STREAM:PAYLOAD-NINE"),
            (10, "STREAM:PAYLOAD-TEN"),
        ],
    );
    detached_but_kept(&mut s);
    assert_eq!(listed(&s), [("b.txt".into(), "b.txt".into(), payload())]);
    assert!(!saved_holds(&s, "PAYLOAD-NINE"), "nothing else uses it");
    assert!(!saved_holds(&s, "PAYLOAD-TEN"), "nothing else uses it");
}

#[test]
fn a_use_at_the_end_of_a_long_chain_of_objects_counts() {
    let links: Vec<(u32, String)> = (20..400)
        .map(|n| (n, format!("<< /Next {} 0 R >>", n + 1)))
        .collect();
    let mut objects = vec![SPEC, FILE];
    objects.extend(links.iter().map(|(n, body)| (*n, body.as_str())));
    objects.push((400, "[6 0 R]"));
    let mut s = session("(a.txt) 6 0 R", "", "/PieceInfo 20 0 R", &objects);
    detached_but_kept(&mut s);
}

#[test]
fn an_object_that_cannot_be_read_counts_as_a_use() {
    let deep = format!("{}6 0 R{}", "[".repeat(300), "]".repeat(300));
    let mut s = session(
        "(a.txt) 6 0 R",
        "",
        "/PieceInfo 9 0 R",
        &[SPEC, FILE, (9, &deep)],
    );
    assert!(
        s.document().unreadable_object(ObjId::new(9, 0)),
        "precondition"
    );
    s.attachments_mut().detach_file(b"a.txt").expect("detach");
    assert!(listed(&s).is_empty());
    assert!(s.view().value(ObjId::new(6, 0)).is_some());
    assert!(s.view().value(ObjId::new(8, 0)).is_some());
}

/// `a.txt` is gone with its bytes, and undo brings both back.
fn detached_and_freed(mut s: EditSession) {
    let before = listed(&s);
    assert_eq!(before.len(), 1);
    s.attachments_mut().detach_file(b"a.txt").expect("detach");
    assert!(listed(&s).is_empty());
    assert!(!saved_holds(&s, PAYLOAD), "nothing uses it: freed");
    assert!(!saved_holds(&s, "/AF"), "no association is left behind");
    s.history_mut().undo().expect("undo");
    assert_eq!(listed(&s), before);
}

#[test]
fn a_file_nothing_else_uses_is_freed() {
    detached_and_freed(session("(a.txt) 6 0 R", "", "", &[SPEC, FILE]));
}

#[test]
fn a_file_only_the_catalogs_associated_files_list_is_freed() {
    detached_and_freed(session("(a.txt) 6 0 R", "/AF [6 0 R]", "", &[SPEC, FILE]));
}

#[test]
fn a_file_only_an_unreachable_object_names_is_freed() {
    detached_and_freed(session(
        "(a.txt) 6 0 R",
        "",
        "",
        &[SPEC, FILE, (9, "[6 0 R 8 0 R]")],
    ));
}

#[test]
fn a_file_that_points_back_at_its_own_specification_is_freed() {
    let cyclic = "<< /Type /Filespec /F (a.txt) /EF << /F 8 0 R >> /Self 9 0 R >>";
    detached_and_freed(session(
        "(a.txt) 6 0 R",
        "",
        "",
        &[(6, cyclic), FILE, (9, "[6 0 R]")],
    ));
}

#[test]
fn a_file_specification_written_in_the_name_tree_frees_its_stream() {
    detached_and_freed(session(
        "(a.txt) << /Type /Filespec /F (a.txt) /EF << /F 8 0 R >> >>",
        "",
        "",
        &[FILE],
    ));
}
