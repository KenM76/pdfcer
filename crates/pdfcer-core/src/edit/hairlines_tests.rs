#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic
)] // tests

use crate::edit::{CommandKind, EditSession};
use crate::pageops::tests_support::build_pdf_bytes;
use crate::preflight::{HAIRLINES_NOT_COVERED, hairlines_in};
use crate::vector::{PathObject, VectorObject};
use pdfcer_model::document::Document;
use pdfcer_model::writer::SaveOptions;

fn session() -> EditSession {
    EditSession::new(Document::from_bytes(fixture()).unwrap())
}

fn path(o: &VectorObject) -> PathObject {
    match o {
        VectorObject::Path(p) => p.clone(),
        other => panic!("not a path: {other:?}"),
    }
}

#[test]
fn widens_each_hairline_to_exactly_the_minimum_in_one_undo() {
    let mut s = session();
    let depth = s.history().undo_depth();
    let report = s.preflight_mut().fix_hairlines(&[0, 0], 0.25).unwrap();
    assert_eq!(report.changed, 4);
    assert_eq!(report.zero_width, 1);
    assert_eq!(report.per_page, vec![(0, 4)]);
    assert_eq!(report.forms.len(), 1);
    assert!(report.skipped.is_empty());
    assert!(
        report
            .disclosures
            .iter()
            .any(|d| d == HAIRLINES_NOT_COVERED)
    );
    assert!(
        report
            .disclosures
            .iter()
            .any(|d| d.contains("pdf dimensions"))
    );

    let objs = s.objects_mut().page_objects(0).unwrap();
    assert!(hairlines_in(&objs, 0.25).is_empty());
    assert!((path(&objs.objects[0]).line_width - 0.25).abs() < 1e-9);
    assert!((path(&objs.objects[1]).line_width - 0.5).abs() < 1e-9);
    assert!((path(&objs.objects[2]).line_width - 1.0).abs() < 1e-12);
    assert!((path(&objs.objects[3]).line_width - 0.25).abs() < 1e-9);
    assert!((path(&objs.leaves[0].object).line_width - 0.125).abs() < 1e-9);

    assert_eq!(s.history().undo_depth(), depth + 1);
    assert_eq!(s.history_mut().undo(), Some(CommandKind::FixHairlines));
    assert_eq!(
        hairlines_in(&s.objects_mut().page_objects(0).unwrap(), 0.25).len(),
        4
    );
}

#[test]
fn a_second_run_and_a_clean_page_change_nothing() {
    let mut s = session();
    s.preflight_mut().fix_hairlines(&[0], 0.25).unwrap();
    let depth = s.history().undo_depth();
    let again = s.preflight_mut().fix_hairlines(&[0], 0.25).unwrap();
    assert_eq!(again.changed, 0);
    assert_eq!(again.disclosures, vec![HAIRLINES_NOT_COVERED.to_owned()]);
    assert_eq!(s.history().undo_depth(), depth);
}

#[test]
fn untouched_objects_are_not_rewritten() {
    let original = fixture();
    let mut s = session();
    s.preflight_mut().fix_hairlines(&[0], 0.25).unwrap();
    let saved = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    assert!(saved.starts_with(&original));
    let tail = String::from_utf8_lossy(&saved[original.len()..]).into_owned();
    for untouched in ["1 0 obj", "2 0 obj", "6 0 obj"] {
        assert!(!tail.contains(untouched), "{untouched} was rewritten");
    }
    let reopened = Document::from_bytes(saved).unwrap();
    let pages = pdfcer_model::page_tree::pages(&reopened).unwrap();
    assert!(
        crate::preflight::hairlines(&reopened.view(), &pages[0], 0.25)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn refuses_a_bad_minimum_and_a_missing_page() {
    let mut s = session();
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(s.preflight_mut().fix_hairlines(&[0], bad).is_err());
    }
    assert!(matches!(
        s.preflight_mut().fix_hairlines(&[3], 0.25),
        Err(crate::edit::EditError::PageOutOfRange { index: 3, count: 1 })
    ));
    assert_eq!(s.history().undo_depth(), 0);
}

/// Page objects: 0 is 0.1 wide at scale 1; 1 is 0.4 wide under a 3-by-0.5
/// scale (0.2 on its thin axis, 0.49 by the geometric mean); 2 is 1 wide; 3 is
/// width 0. Leaf 0 is 0.05 wide in `Fm0`, drawn at scale 2. Object 6 is never
/// touched.
fn fixture() -> Vec<u8> {
    let page = "0.1 w 0 0 20 20 re S\n\
                q 3 0 0 0.5 30 0 cm 0.4 w 0 0 5 5 re S Q\n\
                1 w 50 50 10 10 re S\n\
                0 w 70 70 5 5 re S\n\
                q 2 0 0 2 10 50 cm /Fm0 Do Q\n";
    let fm0 = "0.05 w 0 0 5 5 re S\n";
    let stream = |dict: &str, body: &str| {
        format!(
            "<< {dict} /Length {} >>\nstream\n{body}endstream",
            body.len()
        )
    };
    let content = stream("", page);
    let form = stream("/Type /XObject /Subtype /Form /BBox [0 0 10 10]", fm0);
    build_pdf_bytes(&[
        (1, "<< /Type /Catalog /Pages 2 0 R /Untouched 6 0 R >>"),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /XObject \
             << /Fm0 5 0 R >> >> /Contents 4 0 R >>",
        ),
        (4, &content),
        (5, &form),
        (6, "<< /Note (left alone) >>"),
    ])
}
