//! Attaching a file replaces the listed file that shows the same name, and
//! never one that shows another, whatever the name-tree keys are.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::attachment_fixture_tests::{
    FILE, PAYLOAD, SPEC, listed, on_pages, saved_holds, session,
};
use pdfcer_core::edit::EditSession;

/// Object 7: a file specification shown as `report.pdf`, embedding object 9.
const REPORT: (u32, &str) = (
    7,
    "<< /Type /Filespec /F (report.pdf) /UF (report.pdf) /EF << /F 9 0 R >> >>",
);
/// Object 9: the bytes of `report.pdf`.
const REPORT_FILE: (u32, &str) = (9, "STREAM:REPORT-NINE");

fn row(key: &str, name: &str, bytes: &str) -> (String, String, Option<Vec<u8>>) {
    (key.into(), name.into(), Some(bytes.as_bytes().to_vec()))
}

/// Attach `NEW` under `name`.
fn attach(s: &mut EditSession, name: &str) {
    s.attachments_mut()
        .attach_file(name, b"NEW", None)
        .expect("attach");
}

#[test]
fn a_taken_key_showing_another_name_is_not_replaced() {
    let mut s = session("(a.txt) 7 0 R", "", "", &[REPORT, REPORT_FILE]);
    let before = listed(&s);
    attach(&mut s, "a.txt");
    assert_eq!(
        listed(&s),
        [
            row("a.txt", "report.pdf", "REPORT-NINE"),
            row("a.txt (2)", "a.txt", "NEW"),
        ]
    );
    s.history_mut().undo().expect("undo");
    assert_eq!(listed(&s), before);
}

#[test]
fn a_file_showing_the_name_under_another_key_is_replaced_in_place() {
    let mut s = session("(k) 6 0 R", "", "", &[SPEC, FILE]);
    let before = listed(&s);
    attach(&mut s, "a.txt");
    assert_eq!(listed(&s), [row("k", "a.txt", "NEW")]);
    assert!(!saved_holds(&s, PAYLOAD), "the replaced file is freed");
    assert_eq!(s.history().undo_depth(), 1, "ONE undo entry");
    s.history_mut().undo().expect("undo");
    assert_eq!(listed(&s), before);
}

#[test]
fn replacing_a_file_an_annotation_uses_keeps_it_there() {
    let page = "/Annots [<< /Type /Annot /Subtype /FileAttachment \
                /Rect [1 1 9 9] /FS 6 0 R >>]";
    let mut s = session("(a.txt) 6 0 R", "/AF [6 0 R]", page, &[SPEC, FILE]);
    attach(&mut s, "a.txt");
    assert_eq!(listed(&s), [row("a.txt", "a.txt", "NEW")]);
    assert_eq!(on_pages(&s), [Some(PAYLOAD.as_bytes().to_vec())]);
}

#[test]
fn two_files_under_one_key_both_survive_an_attach() {
    let mut s = session(
        "(a.txt) 7 0 R (a.txt) 6 0 R",
        "",
        "",
        &[SPEC, REPORT, FILE, REPORT_FILE],
    );
    attach(&mut s, "new.txt");
    assert_eq!(listed(&s).len(), 3);
    attach(&mut s, "a.txt");
    assert_eq!(
        listed(&s),
        [
            row("a.txt", "report.pdf", "REPORT-NINE"),
            row("a.txt (2)", "a.txt", "NEW"),
            row("new.txt", "new.txt", "NEW"),
        ]
    );
}

#[test]
fn an_entry_whose_key_is_not_a_direct_string_survives_an_attach() {
    let mut s = session(
        "11 0 R 7 0 R /m 6 0 R",
        "",
        "",
        &[SPEC, REPORT, FILE, REPORT_FILE, (11, "(k)")],
    );
    attach(&mut s, "z.txt");
    assert_eq!(
        listed(&s),
        [
            row("k", "report.pdf", "REPORT-NINE"),
            row("m", "a.txt", PAYLOAD),
            row("z.txt", "z.txt", "NEW"),
        ]
    );
    for key in [&b"k"[..], b"m"] {
        s.attachments_mut().detach_file(key).expect("found by key");
    }
    assert_eq!(listed(&s), [row("z.txt", "z.txt", "NEW")]);
}

#[test]
fn fresh_keys_stay_unique_and_in_key_order() {
    let mut s = session(
        "(a.txt) 7 0 R (a.txt \\(2\\)) 7 0 R (b) 7 0 R",
        "",
        "",
        &[REPORT, REPORT_FILE],
    );
    attach(&mut s, "a.txt");
    let keys: Vec<String> = listed(&s).into_iter().map(|(key, ..)| key).collect();
    assert_eq!(keys, ["a.txt", "a.txt (2)", "a.txt (3)", "b"]);
}
