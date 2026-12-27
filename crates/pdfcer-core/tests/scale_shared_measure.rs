//! `scale_pages` and `/Measure` dictionaries shared with pages that are not
//! scaled (ISO 32000-2 §12.9): the unscaled pages keep their scale; the
//! scaled pages get a copy, or point at a matching scale.

use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_core::pageops::{ScaleRefusal, ScaleRequest, SharedMeasure};
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::writer::SaveOptions;

fn build_pdf(bodies: &[String]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// A rectilinear measure: `c` millimetres per user-space unit.
fn measure(c: &str) -> String {
    format!(
        "<< /Type /Measure /Subtype /RL /R (scale) \
         /X [<< /U (mm) /C {c} /F /D /D 100 >>] \
         /D [<< /U (mm) /C 1 >>] /A [<< /U (sq mm) /C 1 >>] >>"
    )
}

fn geo_measure() -> String {
    "<< /Type /Measure /Subtype /GEO /GPTS [0 0 0 1 1 1 1 0] /LPTS [0 0 0 1 1 1 1 0] >>".into()
}

fn page(measure_obj: u32) -> String {
    format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
         /VP [<< /Type /Viewport /BBox [0 0 612 792] /Measure {measure_obj} 0 R >>] >>"
    )
}

fn files(page_measures: [u32; 2], bodies: &[String]) -> Vec<u8> {
    let mut all: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
        page(page_measures[0]),
        page(page_measures[1]),
    ];
    all.extend(bodies.iter().cloned());
    build_pdf(&all)
}

/// Objects 3 and 4 are letter pages using `page_measures`; `bodies` follow
/// from object 5. Scaling a page to 1224x1584 doubles it.
fn session(page_measures: [u32; 2], bodies: &[String]) -> EditSession {
    EditSession::new(Document::from_bytes(files(page_measures, bodies)).unwrap())
}

fn double() -> ScaleRequest {
    ScaleRequest::new(1224.0, 1584.0)
}

fn value(s: &EditSession, id: u32) -> Object {
    s.graph().resolved(ObjId::new(id, 0)).clone()
}

fn factor_of(s: &EditSession, id: u32) -> f64 {
    let g = s.graph();
    let m = value(s, id);
    let x = g.resolve(m.as_dict().unwrap().get(b"X").unwrap());
    let first = g.resolve(&x.as_array().unwrap()[0]);
    g.resolve(first.as_dict().unwrap().get(b"C").unwrap())
        .as_number()
        .unwrap()
}

/// The object number the page's first viewport's `/Measure` points at.
fn page_measure(s: &EditSession, page_obj: u32) -> u32 {
    let g = s.graph();
    let p = value(s, page_obj);
    let vp = g.resolve(p.as_dict().unwrap().get(b"VP").unwrap());
    let first = g.resolve(&vp.as_array().unwrap()[0]);
    first
        .as_dict()
        .unwrap()
        .get(b"Measure")
        .unwrap()
        .as_reference()
        .unwrap()
        .num
}

fn counts(r: &pdfcer_core::pageops::ScaleReport) -> (usize, usize, usize) {
    (
        r.measures_rescaled_in_place,
        r.measures_copied,
        r.measures_reused,
    )
}

fn shared_with_unscaled() -> EditSession {
    session([5, 5], &[measure("0.05")])
}

#[test]
fn a_measure_shared_with_an_unscaled_page_keeps_its_value_and_the_scaled_page_gets_a_copy() {
    let mut s = shared_with_unscaled();
    let before = value(&s, 5);
    let report = s.page_ops_mut().scale_pages(&[0], &double()).unwrap();

    assert_eq!(value(&s, 5), before, "the shared original is untouched");
    assert_eq!(page_measure(&s, 4), 5, "the unscaled page still uses it");
    let copy = page_measure(&s, 3);
    assert_ne!(copy, 5);
    assert!((factor_of(&s, copy) - 0.025).abs() < 1e-12);
    assert_eq!(counts(&report), (0, 1, 0));
}

#[test]
fn a_measure_only_scaled_pages_use_is_rescaled_in_place() {
    let mut s = session([5, 6], &[measure("0.05"), measure("0.05")]);
    let other = value(&s, 6);
    let report = s.page_ops_mut().scale_pages(&[0], &double()).unwrap();

    assert_eq!(page_measure(&s, 3), 5);
    assert!((factor_of(&s, 5) - 0.025).abs() < 1e-12);
    assert_eq!(value(&s, 6), other);
    assert_eq!(counts(&report), (1, 0, 0));
}

#[test]
fn reuse_points_the_scaled_page_at_a_measure_that_already_matches() {
    let mut s = session([5, 5], &[measure("0.05"), measure("0.025")]);
    let (shared, matching) = (value(&s, 5), value(&s, 6));
    let request = double().with_shared_measure(SharedMeasure::Reuse(ObjId::new(6, 0)));
    let report = s.page_ops_mut().scale_pages(&[0], &request).unwrap();

    assert_eq!(page_measure(&s, 3), 6);
    assert_eq!(page_measure(&s, 4), 5);
    assert_eq!((value(&s, 5), value(&s, 6)), (shared, matching));
    assert_eq!(counts(&report), (0, 0, 1));
}

#[test]
fn reuse_of_a_measure_with_another_factor_is_refused_and_nothing_changes() {
    let mut s = session([5, 5], &[measure("0.05"), measure("0.03")]);
    let request = double().with_shared_measure(SharedMeasure::Reuse(ObjId::new(6, 0)));
    let err = s.page_ops_mut().scale_pages(&[0], &request).unwrap_err();

    assert!(matches!(
        err,
        EditError::ScaleRefused(ScaleRefusal::ReuseMismatch { page_index: 0, .. })
    ));
    assert!(!s.history().is_modified());
}

#[test]
fn reuse_of_something_that_is_not_a_measure_is_refused() {
    let mut s = session([5, 5], &[measure("0.05"), "<< /Type /Annot >>".into()]);
    let request = double().with_shared_measure(SharedMeasure::Reuse(ObjId::new(6, 0)));
    let err = s.page_ops_mut().scale_pages(&[0], &request).unwrap_err();

    assert!(matches!(
        err,
        EditError::ScaleRefused(ScaleRefusal::ReuseNotAMeasure { .. })
    ));
    assert!(!s.history().is_modified());
}

#[test]
fn a_geospatial_measure_is_left_alone_and_reported_not_copied() {
    let mut s = session([5, 5], &[geo_measure()]);
    let before = value(&s, 5);
    let report = s.page_ops_mut().scale_pages(&[0], &double()).unwrap();

    assert_eq!(value(&s, 5), before);
    assert_eq!(page_measure(&s, 3), 5);
    assert_eq!(report.geo_measures_unchanged, 1);
    assert_eq!(counts(&report), (0, 0, 0));
}

#[test]
fn a_factor_a_pdf_real_cannot_hold_is_refused_not_written() {
    // PDF numbers have no exponent syntax (§7.3.3), so spell them out.
    let tiny = format!("0.{}2", "0".repeat(37));
    let huge = format!("3{}.0", "0".repeat(38));
    for (c, request) in [(tiny, double()), (huge, ScaleRequest::new(306.0, 396.0))] {
        let mut s = session([5, 5], &[measure(&c)]);
        let err = s.page_ops_mut().scale_pages(&[0], &request).unwrap_err();
        assert!(
            matches!(
                err,
                EditError::ScaleRefused(ScaleRefusal::MeasureFactor { page_index: 0 })
            ),
            "{c}: {err:?}"
        );
        assert!(!s.history().is_modified(), "{c}");
    }
}

#[test]
fn the_query_lists_measures_whose_factor_matches_within_precision() {
    let s = session(
        [6, 7],
        &[
            measure("0.05"),
            measure("0.025"),
            measure("0.0250000001"),
            measure("0.03"),
            geo_measure(),
        ],
    );
    let found = s.page_ops().matching_measures(0.025).unwrap();
    let got: Vec<(u32, Vec<usize>, Option<String>)> = found
        .iter()
        .map(|m| (m.id.num, m.pages.clone(), m.unit.clone()))
        .collect();
    assert_eq!(
        got,
        vec![
            (6, vec![0], Some("mm".into())),
            (7, vec![1], Some("mm".into()))
        ]
    );
}

#[test]
fn the_unscaled_pages_objects_are_byte_identical_or_omitted_in_both_saves() {
    fn slice(bytes: &[u8], number: u32) -> Option<Vec<u8>> {
        let key = format!("\n{number} 0 obj\n").into_bytes();
        let at = bytes.windows(key.len()).position(|w| w == key)?;
        let end = bytes[at..].windows(6).position(|w| w == b"endobj")?;
        Some(bytes[at..at + end].to_vec())
    }
    let original = files([5, 5], &[measure("0.05")]);
    let mut s = session([5, 5], &[measure("0.05")]);
    s.page_ops_mut().scale_pages(&[0], &double()).unwrap();

    let (full, _) = s.to_full_bytes(&SaveOptions::identity()).unwrap();
    for n in [4, 5] {
        assert_eq!(slice(&full, n), slice(&original, n), "object {n}, full");
    }
    let (inc, _) = s.to_incremental_bytes(&SaveOptions::identity()).unwrap();
    assert_eq!(&inc[..original.len()], &original[..]);
    let appended = &inc[original.len()..];
    for n in [4, 5] {
        assert_eq!(slice(appended, n), None, "object {n}, incremental");
    }
}

#[test]
fn shared_measures_names_the_scale_its_factor_and_both_page_lists() {
    let s = shared_with_unscaled();
    let found = s.page_ops().shared_measures(&[0], &double()).unwrap();
    assert_eq!(found.len(), 1);
    let f = &found[0];
    assert_eq!(f.id.num, 5);
    assert_eq!(f.unit.as_deref(), Some("mm"));
    assert!((f.factor - 0.025).abs() < 1e-12);
    assert_eq!(f.scaled_pages, vec![0]);
    assert_eq!(f.outside_pages, vec![1]);
}

#[test]
fn shared_measures_is_empty_when_nothing_is_shared() {
    let s = session([5, 6], &[measure("0.05"), measure("0.05")]);
    assert!(
        s.page_ops()
            .shared_measures(&[0], &double())
            .unwrap()
            .is_empty()
    );
    assert!(
        s.page_ops()
            .shared_measures(&[], &double())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn shared_measures_is_empty_when_every_user_is_selected() {
    let s = shared_with_unscaled();
    assert!(
        s.page_ops()
            .shared_measures(&[0, 1], &double())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn shared_measures_skips_geospatial_measures() {
    let s = session([5, 5], &[geo_measure()]);
    assert!(
        s.page_ops()
            .shared_measures(&[0], &double())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn shared_measures_rejects_a_page_out_of_range() {
    let s = shared_with_unscaled();
    assert!(matches!(
        s.page_ops().shared_measures(&[9], &double()),
        Err(EditError::PageOutOfRange { .. })
    ));
}

#[test]
fn the_found_factor_is_the_one_the_scale_verb_computes_and_matching_measures_finds_it() {
    let mut s = shared_with_unscaled();
    let found = s.page_ops().shared_measures(&[0], &double()).unwrap();
    let factor = found[0].factor;
    let matches = s.page_ops().matching_measures(factor).unwrap();
    assert!(matches.is_empty(), "no page uses a 0.025 scale yet");
    s.page_ops_mut().scale_pages(&[0], &double()).unwrap();
    let copy = page_measure(&s, 3);
    assert_eq!(factor_of(&s, copy), factor);
    let after = s.page_ops().matching_measures(factor).unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id.num, copy);
}

#[test]
fn the_found_factor_finds_an_existing_scale_to_reuse() {
    let page = |m: u32| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /VP [<< /Type /Viewport /BBox [0 0 612 792] /Measure {m} 0 R >>] >>"
        )
    };
    let bytes = build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".into(),
        page(6),
        page(6),
        page(7),
        measure("0.05"),
        measure("0.025"),
    ]);
    let mut s = EditSession::new(Document::from_bytes(bytes).unwrap());
    let found = s.page_ops().shared_measures(&[0], &double()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].outside_pages, vec![1]);
    let matches = s.page_ops().matching_measures(found[0].factor).unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].id.num, 7);
    let request = double().with_shared_measure(SharedMeasure::Reuse(matches[0].id));
    let report = s.page_ops_mut().scale_pages(&[0], &request).unwrap();
    assert_eq!(counts(&report), (0, 0, 1));
}
