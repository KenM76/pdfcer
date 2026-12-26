//! A revision the scan could not fully look at is counted unreadable, never
//! reported clean: an unloadable form object, a stored value that will not
//! load or decode, and a form read that stopped at a cap.

use pdfcer_model::document::Document;
use pdfcer_password_history::{PasswordValueScan, scan_stored_password_values};

fn scan(bytes: &[u8]) -> PasswordValueScan {
    scan_stored_password_values(bytes, Document::from_bytes)
}

/// Objects 1.. in order; object 1 is the catalog.
fn assemble(objs: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offs = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let at = out.len();
    let n = objs.len() + 1;
    out.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in offs {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n").as_bytes(),
    );
    out
}

/// Catalog (with `extra` entries), one page, then `rest` as objects 4...
fn file(extra: &str, rest: &[&str]) -> Vec<u8> {
    let mut objs = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {extra} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>".to_owned(),
    ];
    objs.extend(rest.iter().map(|o| (*o).to_owned()));
    assemble(&objs)
}

fn form(fields: &str, rest: &[&str]) -> Vec<u8> {
    file(&format!("/AcroForm << /Fields {fields} >>"), rest)
}

const PIN: &str = "/T (pin) /FT /Tx /Ff 8192";
const BROKEN: &str = "<< /Odd ) >>";
const STREAM: &str = "<< /Length 7 >>\nstream\nhunter2\nendstream";

fn pin_with(v: &str, extra: &[&str]) -> PasswordValueScan {
    let mut rest = vec![format!("<< {PIN} /V {v} >>")];
    rest.extend(extra.iter().map(|e| (*e).to_owned()));
    let refs: Vec<&str> = rest.iter().map(String::as_str).collect();
    scan(&form("[4 0 R]", &refs))
}

fn counts(s: &PasswordValueScan) -> (usize, usize) {
    (s.unreadable_revisions, s.stored.len())
}

#[test]
fn a_form_object_that_will_not_load_counts_its_revision_as_unreadable() {
    let cases = [
        file("/AcroForm 4 0 R", &[BROKEN]), // the /AcroForm object
        form("4 0 R", &[BROKEN]),           // /Fields itself
        form("[4 0 R]", &[BROKEN]),         // a field
        form("[4 0 R]", &["<< /T (f) /Kids [5 0 R] >>", BROKEN]), // a /Kids entry
    ];
    for (i, bytes) in cases.iter().enumerate() {
        assert_eq!(counts(&scan(bytes)), (1, 0), "case {i}");
    }
}

#[test]
fn a_reference_to_nothing_is_no_form_and_no_field_not_an_unreadable_one() {
    // Guard on the other side: passes with or without the fix.
    assert_eq!(counts(&scan(&file("/AcroForm 9 0 R", &[]))), (0, 0));
    assert_eq!(counts(&scan(&form("[9 0 R]", &[]))), (0, 0));
}

#[test]
fn a_value_held_as_a_stream_array_or_name_is_stored() {
    assert_eq!(counts(&pin_with("5 0 R", &[STREAM])), (0, 1), "stream");
    assert_eq!(counts(&pin_with("[(hunter2)]", &[])), (0, 1), "array");
    assert_eq!(
        counts(&pin_with("[5 0 R]", &[STREAM])),
        (0, 1),
        "array of stream"
    );
    assert_eq!(counts(&pin_with("/Off", &[])), (0, 1), "name");
}

#[test]
fn a_value_that_holds_no_text_is_not_stored() {
    for v in ["()", "<>", "<FEFF>", "[]"] {
        assert_eq!(counts(&pin_with(v, &[])), (0, 0), "/V {v}");
    }
    let empty = "<< /Length 0 >>\nstream\n\nendstream";
    assert_eq!(counts(&pin_with("5 0 R", &[empty])), (0, 0), "empty stream");
}

#[test]
fn a_stored_value_that_will_not_load_or_decode_counts_the_revision_unreadable() {
    let bad_flate = "<< /Length 7 /Filter /FlateDecode >>\nstream\nhunter2\nendstream";
    assert_eq!(
        counts(&pin_with("5 0 R", &[bad_flate])),
        (1, 0),
        "undecodable stream"
    );
    assert_eq!(
        counts(&pin_with("5 0 R", &[BROKEN])),
        (1, 0),
        "unloadable value"
    );
    assert_eq!(
        counts(&pin_with("[5 0 R]", &[BROKEN])),
        (1, 0),
        "unloadable element"
    );
}

#[test]
fn a_reference_chain_past_the_limit_counts_the_revision_unreadable() {
    // 40 hops, more than MAX_RESOLVE_DEPTH (32), ending at a stored string.
    let mut rest = vec![format!("<< {PIN} /V 5 0 R >>")];
    rest.extend((5..45).map(|n| format!("{} 0 R", n + 1)));
    rest.push("(hunter2)".to_owned());
    let refs: Vec<&str> = rest.iter().map(String::as_str).collect();
    assert_eq!(counts(&scan(&form("[4 0 R]", &refs))), (1, 0));
}

#[test]
fn a_value_inherited_down_the_kids_is_found() {
    let bytes = form(
        "[4 0 R]",
        &[
            "<< /T (form) /FT /Tx /Ff 8192 /V /Off /Kids [5 0 R] >>",
            "<< /T (pin) /Parent 4 0 R /Subtype /Widget /Rect [10 10 100 30] >>",
        ],
    );
    let found = scan(&bytes);
    assert_eq!(counts(&found), (0, 1), "{found:?}");
    assert_eq!(
        found.stored.first().map(|s| s.field.as_str()),
        Some("form.pin")
    );
}

/// A chain of `depth` nested `/Kids`, the deepest a password field storing
/// a value: objects 4.. are the chain, the last one the password field.
fn nested(depth: usize) -> Vec<u8> {
    let mut rest: Vec<String> = (0..depth)
        .map(|i| format!("<< /T (n{i}) /Kids [{} 0 R] >>", i + 5))
        .collect();
    rest.push(format!("<< {PIN} /V (hunter2) >>"));
    let refs: Vec<&str> = rest.iter().map(String::as_str).collect();
    form("[4 0 R]", &refs)
}

#[test]
fn a_form_read_stopped_at_the_depth_cap_counts_the_revision_unreadable() {
    // Guard: the same shape inside the cap is found and clean.
    assert_eq!(counts(&scan(&nested(10))), (0, 1));
    // MAX_FIELD_TREE_DEPTH is 64: the password field at depth 70 is never read.
    assert_eq!(counts(&scan(&nested(70))), (1, 0));
}

#[test]
fn a_form_read_stopped_at_the_field_count_cap_counts_the_revision_unreadable() {
    // MAX_FORM_FIELDS is 500,000: the password field after that many plain
    // fields is never read.
    let mut fields = "[".to_owned();
    fields.push_str(&"4 0 R ".repeat(pdfcer_forms::forms::MAX_FORM_FIELDS));
    fields.push_str("5 0 R]");
    let bytes = form(
        &fields,
        &[
            "<< /T (plain) /FT /Tx >>",
            &format!("<< {PIN} /V (hunter2) >>"),
        ],
    );
    assert_eq!(counts(&scan(&bytes)), (1, 0));
}
