//! A field clip leaves out the actions that name an object of the source
//! document, and names by full name the fields a form action lists by
//! reference (ISO 32000-1 §12.6.4.2, §12.6.2 `/Next`, §12.7.5.2, §12.7.5.3,
//! §12.6.4.10).
//!
//! The fixture is a two-page document whose push button `go` (object 4, a
//! merged field and widget on page 1) carries the action under test. Objects
//! 11 and 12 are spare action slots the tests fill; the text fields `name`
//! and `grp.kid` are what form actions list.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::EditSession;
use pdfcer_forms::formclip::{FieldClip, FieldPasteOutcome, FieldPastePolicy, PasteTooltip};
use pdfcer_forms::forms;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::page_tree::Rect;

use super::block_layout::build_pdf;

const JS: &str = "<< /S /JavaScript /JS (app.alert\\(1\\)) >>";
const GO_PAGE_2: &str = "<< /S /GoTo /D [9 0 R /Fit] >>";

/// The fixture, with `button` appended to the button's dictionary and
/// objects 11 and 12 holding `spare`.
fn form(button: &str, spare: [&str; 2]) -> EditSession {
    form_naming("(name)", button, spare)
}

/// [`form`], with `name`'s `/T` written as `t`.
fn form_naming(t: &str, button: &str, spare: [&str; 2]) -> EditSession {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R 9 0 R] /Count 2 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 8 0 R \
         /Annots [4 0 R 5 0 R 13 0 R] >>",
        &format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (go) /P 3 0 R \
             /Rect [100 600 200 630] /F 4 /AP << /N 7 0 R >> {button} >>"
        ),
        &format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T {t} /P 3 0 R /Rect [100 500 300 530] >>"
        ),
        "<< /T (grp) /FT /Tx /Kids [13 0 R] >>",
        "STREAM:0 0 1 rg 0 0 100 30 re f",
        "STREAM:BT ET",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 10 0 R >>",
        "STREAM:0 0 m 612 792 l S",
        spare[0],
        spare[1],
        "<< /Type /Annot /Subtype /Widget /T (kid) /Parent 6 0 R /P 3 0 R \
         /Rect [100 400 300 430] >>",
    ];
    let bodies: Vec<String> = bodies.iter().map(|b| (*b).to_owned()).collect();
    EditSession::new(Document::from_bytes(build_pdf(&bodies)).expect("fixture"))
}

fn copy(s: &EditSession) -> FieldClip {
    FieldClip::from_bytes(&s.forms().copy_field("go").unwrap().to_bytes()).unwrap()
}

fn paste(s: &mut EditSession, clip: &FieldClip) -> FieldPasteOutcome {
    let policy = FieldPastePolicy::NewField {
        name: "pasted".to_owned(),
        tooltip: PasteTooltip::Declined,
        copy_value: true,
        copy_actions: true,
    };
    let rect = Rect {
        llx: 100.0,
        lly: 100.0,
        urx: 200.0,
        ury: 130.0,
    };
    s.forms_mut()
        .paste_field(clip, 0, rect, &policy)
        .expect("paste")
}

/// The pasted (merged) field's dictionary, read back from the saved bytes,
/// with `/A` and `/AA` and every action they reach resolved into direct
/// values so a test compares what an action does, not how it is stored.
fn pasted(s: &EditSession) -> Dict {
    let (bytes, _) = s.to_full_bytes(&Default::default()).expect("save");
    let doc = Document::from_bytes(bytes).expect("reopen");
    let view = doc.view();
    let field = forms::parse_acroform(&view)
        .and_then(|f| f.field_by_name("pasted").cloned())
        .expect("pasted field");
    let mut dict = view.resolved(field.id).as_dict().cloned().expect("dict");
    for key in [&b"A"[..], b"AA"] {
        if let Some(value) = dict.get(key).cloned() {
            dict.insert(key.into(), direct(&view, &value, 0));
        }
    }
    dict
}

fn direct<G: ObjectGraph + ?Sized>(graph: &G, value: &Object, depth: usize) -> Object {
    assert!(depth < 16, "an action cycle survived the paste");
    match graph.resolve(value) {
        Object::Dict(d) => Object::Dict(Dict(
            d.iter()
                .map(|(k, v)| match k.as_bytes() {
                    b"Next" | b"U" | b"D" | b"E" | b"X" => (k.clone(), direct(graph, v, depth + 1)),
                    _ => (k.clone(), v.clone()),
                })
                .collect(),
        )),
        Object::Array(items) => Object::Array(
            items
                .iter()
                .map(|v| match v {
                    Object::Reference(_) if matches!(graph.resolve(v), Object::Dict(_)) => {
                        direct(graph, v, depth + 1)
                    }
                    other => other.clone(),
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

fn s(text: &str) -> Object {
    Object::String(text.as_bytes().to_vec())
}

fn action(dict: &Dict) -> Option<&Dict> {
    dict.get(b"A").and_then(Object::as_dict)
}

#[test]
fn a_go_to_page_button_copies_without_the_source_page_tree() {
    let bare = copy(&form("", [JS, JS])).object_count();
    let s0 = form(&format!("/A {GO_PAGE_2}"), [JS, JS]);
    let clip = copy(&s0);
    assert_eq!(clip.object_count(), bare, "no page, page tree or content");
    assert_eq!(clip.dropped_actions(), 1);
    let mut s0 = s0;
    let outcome = paste(&mut s0, &clip);
    assert_eq!(outcome.dropped_actions, 1);
    assert!(
        outcome
            .disclosures
            .iter()
            .any(|d| d.contains("1 action on the copied field \"go\" did not travel")),
        "{:?}",
        outcome.disclosures
    );
    assert!(pasted(&s0).get(b"A").is_none());
}

#[test]
fn a_named_destination_and_a_uri_travel_as_they_were() {
    for (a, kept) in [
        ("<< /S /GoTo /D (chapter1) >>", "D"),
        ("<< /S /URI /URI (https://example.com/) >>", "URI"),
        ("<< /S /GoToR /F (other.pdf) /D [0 /Fit] >>", "F"),
    ] {
        let mut s0 = form(&format!("/A {a}"), [JS, JS]);
        let clip = copy(&s0);
        assert_eq!(clip.dropped_actions(), 0, "{a}");
        let outcome = paste(&mut s0, &clip);
        assert_eq!(outcome.dropped_actions, 0);
        assert!(
            !outcome
                .disclosures
                .iter()
                .any(|d| d.contains("did not travel")),
            "{:?}",
            outcome.disclosures
        );
        let dict = pasted(&s0);
        assert!(action(&dict).unwrap().get(kept.as_bytes()).is_some(), "{a}");
    }
}

#[test]
fn a_chain_keeps_the_actions_before_a_bound_one() {
    // JS -> 11 (JS) -> 12 (go to page 2) -> URI: the page jump and the URI
    // after it go; the two scripts before it stay.
    let first = "/A << /S /JavaScript /JS (one) /Next 11 0 R >>";
    let second = "<< /S /JavaScript /JS (two) /Next 12 0 R >>";
    let third = "<< /S /GoTo /D [9 0 R /Fit] /Next << /S /URI /URI (x) >> >>";
    let mut s0 = form(first, [second, third]);
    let clip = copy(&s0);
    assert_eq!(clip.dropped_actions(), 2);
    let outcome = paste(&mut s0, &clip);
    assert!(
        outcome.disclosures.iter().any(|d| d.contains("2 actions")),
        "{:?}",
        outcome.disclosures
    );
    let dict = pasted(&s0);
    let one = action(&dict).unwrap();
    assert_eq!(one.get(b"JS"), Some(&s("one")));
    let two = one.get(b"Next").and_then(Object::as_dict).unwrap();
    assert_eq!(two.get(b"JS"), Some(&s("two")));
    assert!(two.get(b"Next").is_none(), "the bound action and after");
}

#[test]
fn an_array_of_actions_keeps_the_ones_before_a_bound_one() {
    let a = format!("/A << /S /JavaScript /JS (one) /Next [11 0 R {GO_PAGE_2} 12 0 R] >>");
    let mut s0 = form(&a, ["<< /S /JavaScript /JS (two) >>", JS]);
    let clip = copy(&s0);
    assert_eq!(clip.dropped_actions(), 2);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let next = action(&dict)
        .unwrap()
        .get(b"Next")
        .and_then(Object::as_array);
    let next = next.unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].as_dict().unwrap().get(b"JS"), Some(&s("two")));
}

#[test]
fn a_next_cycle_ends_without_dropping_anything() {
    // 11 -> 12 -> 11: §12.6.2 runs each action once.
    let mut s0 = form(
        "/A 11 0 R",
        [
            "<< /S /JavaScript /JS (one) /Next 12 0 R >>",
            "<< /S /JavaScript /JS (two) /Next 11 0 R >>",
        ],
    );
    let clip = copy(&s0);
    assert_eq!(clip.dropped_actions(), 0);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let one = action(&dict).unwrap();
    assert_eq!(one.get(b"JS"), Some(&s("one")));
    let two = one.get(b"Next").and_then(Object::as_dict).unwrap();
    assert_eq!(two.get(b"JS"), Some(&s("two")));
    assert!(two.get(b"Next").is_none(), "the back edge is cut");
}

#[test]
fn every_action_type_bound_to_the_source_is_left_out() {
    for a in [
        "<< /S /Thread /D 11 0 R >>",
        "<< /S /GoTo3DView /TA 11 0 R /V 0 >>",
        "<< /S /Rendition /AN 11 0 R /OP 0 >>",
        "<< /S /Movie /Annotation 11 0 R >>",
        "<< /S /RichMediaExecute /TA 11 0 R /CMD << >> >>",
        "<< /S /SetOCGState /State [/OFF 11 0 R] >>",
        "<< /S /GoToDp /Dp 11 0 R >>",
        "<< /S /GoTo /D 12 0 R >>",
    ] {
        let s0 = form(
            &format!("/A {a}"),
            ["<< /Type /OCG /Name (x) >>", "[9 0 R /Fit]"],
        );
        let bare = copy(&form("", ["<< /Type /OCG /Name (x) >>", "[9 0 R /Fit]"]));
        let clip = copy(&s0);
        assert_eq!(clip.dropped_actions(), 1, "{a}");
        assert_eq!(clip.object_count(), bare.object_count(), "{a}");
    }
}

#[test]
fn a_structure_destination_is_left_behind_and_the_go_to_travels() {
    let mut s0 = form(
        "/A << /S /GoTo /D (named) /SD [11 0 R] >>",
        ["<< /S /P >>", JS],
    );
    let clip = copy(&s0);
    assert_eq!(clip.dropped_actions(), 0);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let go = action(&dict).unwrap();
    assert_eq!(go.get(b"D"), Some(&s("named")));
    assert!(go.get(b"SD").is_none());
}

#[test]
fn a_reset_action_names_its_fields_by_name() {
    let mut s0 = form(
        "/A << /S /ResetForm /Fields [5 0 R 13 0 R (lit)] >>",
        [JS, JS],
    );
    let clip = copy(&s0);
    assert_eq!(clip.dropped_actions(), 0);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let fields = action(&dict)
        .unwrap()
        .get(b"Fields")
        .and_then(Object::as_array);
    assert_eq!(
        fields.unwrap(),
        [s("name"), s("grp.kid"), s("lit")].as_slice()
    );
}

#[test]
fn a_submit_naming_its_parent_by_reference_names_it_by_name() {
    let mut s0 = form(
        "/A << /S /SubmitForm /F (https://example.com/) /Fields 11 0 R >>",
        ["[6 0 R]", JS],
    );
    let clip = copy(&s0);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let fields = action(&dict)
        .unwrap()
        .get(b"Fields")
        .and_then(Object::as_array);
    assert_eq!(fields.unwrap(), [s("grp")].as_slice());
}

#[test]
fn an_include_list_naming_no_field_is_left_out() {
    // Object 8 is a content stream, not a field: an empty include list
    // would reset every field.
    let s0 = form("/A << /S /ResetForm /Fields [8 0 R] >>", [JS, JS]);
    assert_eq!(copy(&s0).dropped_actions(), 1);
    let hide = form("/A << /S /Hide /T 8 0 R >>", [JS, JS]);
    assert_eq!(copy(&hide).dropped_actions(), 1);
}

#[test]
fn an_exclude_list_may_end_empty() {
    let mut s0 = form("/A << /S /ResetForm /Flags 1 /Fields [8 0 R] >>", [JS, JS]);
    let clip = copy(&s0);
    assert_eq!(clip.dropped_actions(), 0);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let reset = action(&dict).unwrap();
    assert_eq!(reset.get(b"Fields"), Some(&Object::Array(Vec::new())));
    assert_eq!(reset.get(b"Flags"), Some(&Object::Integer(1)));
}

#[test]
fn a_hide_action_names_its_target_by_name() {
    let mut s0 = form("/A << /S /Hide /T 5 0 R /H false >>", [JS, JS]);
    let clip = copy(&s0);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let hide = action(&dict).unwrap();
    assert_eq!(hide.get(b"T"), Some(&Object::Array(vec![s("name")])));
}

#[test]
fn a_non_ascii_field_name_is_a_utf16_text_string() {
    // U+540D U+524D, outside PDFDocEncoding (Annex D.3).
    let a = "/A << /S /ResetForm /Fields [5 0 R] >>";
    let mut s0 = form_naming("<FEFF540D524D>", a, [JS, JS]);
    let clip = copy(&s0);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let fields = action(&dict)
        .unwrap()
        .get(b"Fields")
        .and_then(Object::as_array);
    let Object::String(bytes) = &fields.unwrap()[0] else {
        panic!("a text string")
    };
    assert_eq!(bytes, &[0xFE, 0xFF, 0x54, 0x0D, 0x52, 0x4D]);
}

#[test]
fn an_additional_action_trigger_bound_to_the_source_is_left_out() {
    let aa = format!("/AA << /U {GO_PAGE_2} /D {JS} >>");
    let mut s0 = form(&aa, [JS, JS]);
    let clip = copy(&s0);
    assert_eq!(clip.dropped_actions(), 1);
    paste(&mut s0, &clip);
    let dict = pasted(&s0);
    let aa = dict.get(b"AA").and_then(Object::as_dict).unwrap();
    assert!(aa.get(b"U").is_none());
    assert!(aa.get(b"D").is_some());

    let only = form(&format!("/AA << /U {GO_PAGE_2} >>"), [JS, JS]);
    let clip = copy(&only);
    let mut only = only;
    paste(&mut only, &clip);
    assert!(pasted(&only).get(b"AA").is_none(), "an empty /AA goes");
}

#[test]
fn declined_actions_disclose_no_left_out_count() {
    let mut s0 = form(&format!("/A {GO_PAGE_2}"), [JS, JS]);
    let clip = copy(&s0);
    let policy = FieldPastePolicy::NewField {
        name: "pasted".to_owned(),
        tooltip: PasteTooltip::Declined,
        copy_value: true,
        copy_actions: false,
    };
    let rect = Rect {
        llx: 100.0,
        lly: 100.0,
        urx: 200.0,
        ury: 130.0,
    };
    let outcome = s0
        .forms_mut()
        .paste_field(&clip, 0, rect, &policy)
        .expect("paste");
    assert_eq!(outcome.dropped_actions, 0);
}

#[test]
fn an_added_view_counts_the_widget_it_planted() {
    let mut s0 = form(&format!("/A {GO_PAGE_2}"), [JS, JS]);
    let clip = copy(&s0);
    let policy = FieldPastePolicy::AdditionalWidget {
        existing: "go".to_owned(),
    };
    let rect = Rect {
        llx: 300.0,
        lly: 100.0,
        urx: 400.0,
        ury: 130.0,
    };
    let outcome = s0
        .forms_mut()
        .paste_field(&clip, 1, rect, &policy)
        .expect("paste");
    assert_eq!(outcome.dropped_actions, 1);
    assert!(
        outcome
            .disclosures
            .iter()
            .any(|d| d.contains("did not travel")),
        "{:?}",
        outcome.disclosures
    );
}
