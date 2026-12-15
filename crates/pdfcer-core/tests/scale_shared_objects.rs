//! `scale_pages` and viewport or annotation objects that a scaled page shares
//! with an unscaled one: the unscaled page keeps its own, the scaled page
//! gets a copy (or the scale is refused when a copy would dangle).

use pdfcer_core::document::Document;
use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_core::graph::ObjectGraph as _;
use pdfcer_core::object::{ObjId, Object};
use pdfcer_core::pageops::{ScaleRefusal, ScaleRequest};
use pdfcer_core::writer::SaveOptions;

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

const MEASURE: &str = "<< /Type /Measure /Subtype /RL /R (s) \
     /X [<< /U (mm) /C 0.05 /F /D /D 100 >>] /D [<< /U (mm) /C 1 >>] /A [<< /U (sq mm) /C 1 >>] >>";
const VP: &str = "<< /Type /Viewport /BBox [0 0 612 792] /Name (v) /Measure 6 0 R >>";
const ANNOT: &str = "<< /Type /Annot /Subtype /Square /Rect [100 100 200 200] /P 4 0 R \
     /StructParent 7 /NM (a1) >>";

/// Objects 3 and 4 are letter pages with `page_extra` entries; `bodies`
/// follow from object 5.
fn pdf(page_extra: [&str; 2], bodies: &[&str]) -> Vec<u8> {
    let page =
        |extra: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {extra} >>");
    let mut all: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
        page(page_extra[0]),
        page(page_extra[1]),
    ];
    all.extend(bodies.iter().map(|b| (*b).to_string()));
    build_pdf(&all)
}

fn session(page_extra: [&str; 2], bodies: &[&str]) -> EditSession {
    EditSession::new(Document::from_bytes(pdf(page_extra, bodies)).unwrap())
}

fn double() -> ScaleRequest {
    ScaleRequest::new(1224.0, 1584.0)
}

fn value(s: &EditSession, id: u32) -> Object {
    s.graph().resolved(ObjId::new(id, 0)).clone()
}

/// The first reference in `page_obj`'s array `key`.
fn first_ref(s: &EditSession, page_obj: u32, key: &[u8]) -> u32 {
    let g = s.graph();
    let p = value(s, page_obj);
    let held = g.resolve(p.as_dict().unwrap().get(key).unwrap());
    held.as_array().unwrap()[0].as_reference().unwrap().num
}

fn nums(s: &EditSession, id: u32, key: &[u8]) -> Vec<f64> {
    let g = s.graph();
    let d = value(s, id);
    let a = g.resolve(d.as_dict().unwrap().get(key).unwrap());
    a.as_array()
        .unwrap()
        .iter()
        .map(|n| g.resolve(n).as_number().unwrap())
        .collect()
}

#[test]
fn a_viewport_shared_with_an_unscaled_page_stays_put_and_the_scaled_page_gets_a_copy() {
    let mut s = session(["/VP [5 0 R]", "/VP [5 0 R]"], &[VP, MEASURE]);
    let before = value(&s, 5);
    let report = s.page_ops_mut().scale_pages(&[0], &double()).unwrap();

    assert_eq!(value(&s, 5), before, "the shared viewport is untouched");
    assert_eq!(first_ref(&s, 4, b"VP"), 5);
    let copy = first_ref(&s, 3, b"VP");
    assert_ne!(copy, 5);
    assert_eq!(nums(&s, copy, b"BBox"), vec![0.0, 0.0, 1224.0, 1584.0]);
    assert_eq!(report.viewports_copied, 1);
    assert_eq!(report.annotations_copied, 0);
}

#[test]
fn a_viewport_only_scaled_pages_use_is_still_moved_in_place() {
    let mut s = session(["/VP [5 0 R]", ""], &[VP, MEASURE]);
    let report = s.page_ops_mut().scale_pages(&[0], &double()).unwrap();
    assert_eq!(first_ref(&s, 3, b"VP"), 5);
    assert_eq!(nums(&s, 5, b"BBox"), vec![0.0, 0.0, 1224.0, 1584.0]);
    assert_eq!(report.viewports_copied, 0);
}

#[test]
fn a_viewport_array_shared_with_an_unscaled_page_is_not_edited_in_place() {
    let vp = VP.replace("6 0 R", "8 0 R");
    let mut s = session(
        ["/VP 6 0 R", "/VP 6 0 R"],
        &[vp.as_str(), "[5 0 R]", MEASURE, MEASURE],
    );
    let (viewport, array) = (value(&s, 5), value(&s, 6));
    s.page_ops_mut().scale_pages(&[0], &double()).unwrap();
    assert_eq!((value(&s, 5), value(&s, 6)), (viewport, array));
    assert_eq!(nums(&s, first_ref(&s, 3, b"VP"), b"BBox")[2], 1224.0);
}

#[test]
fn an_annotation_shared_with_an_unscaled_page_stays_put_and_the_scaled_page_gets_a_copy() {
    let mut s = session(["/Annots [5 0 R]", "/Annots [5 0 R]"], &[ANNOT]);
    let before = value(&s, 5);
    let report = s.page_ops_mut().scale_pages(&[0], &double()).unwrap();

    assert_eq!(value(&s, 5), before, "the shared annotation is untouched");
    assert_eq!(first_ref(&s, 4, b"Annots"), 5);
    let copy = first_ref(&s, 3, b"Annots");
    assert_ne!(copy, 5);
    assert_eq!(nums(&s, copy, b"Rect"), vec![200.0, 200.0, 400.0, 400.0]);
    let d = value(&s, copy);
    let d = d.as_dict().unwrap();
    assert_eq!(d.get(b"P").unwrap().as_reference().unwrap().num, 3);
    assert!(d.get(b"StructParent").is_none() && d.get(b"NM").is_none());
    assert_eq!(report.annotations_copied, 1);
}

#[test]
fn a_shared_annotation_with_a_popup_is_refused_by_name_and_nothing_changes() {
    let with_popup = "<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /Popup 6 0 R >>";
    let popup = "<< /Type /Annot /Subtype /Popup /Rect [40 40 100 100] /Parent 5 0 R >>";
    let mut s = session(
        ["/Annots [5 0 R 6 0 R]", "/Annots [5 0 R 6 0 R]"],
        &[with_popup, popup],
    );
    let err = s.page_ops_mut().scale_pages(&[0], &double()).unwrap_err();
    assert!(
        matches!(
            err,
            EditError::ScaleRefused(ScaleRefusal::SharedAnnotation { page_index: 0, .. })
        ),
        "{err:?}"
    );
    assert!(err.to_string().contains("page 1"));
    assert!(!s.is_modified());
}

#[test]
fn a_shared_reply_annotation_is_refused_even_when_nothing_else_links_it() {
    let reply = "<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /IRT 6 0 R >>";
    let parent = "<< /Type /Annot /Subtype /Text /Rect [50 50 70 70] >>";
    let mut s = session(["/Annots [5 0 R]", "/Annots [5 0 R]"], &[reply, parent]);
    let err = s.page_ops_mut().scale_pages(&[0], &double()).unwrap_err();
    assert!(
        matches!(
            err,
            EditError::ScaleRefused(ScaleRefusal::SharedAnnotation { page_index: 0, .. })
        ),
        "{err:?}"
    );
    assert!(!s.is_modified());
}

#[test]
fn the_unscaled_pages_shared_objects_are_byte_identical_or_omitted_in_both_saves() {
    fn slice(bytes: &[u8], number: u32) -> Option<Vec<u8>> {
        let key = format!("\n{number} 0 obj\n").into_bytes();
        let at = bytes.windows(key.len()).position(|w| w == key)?;
        let end = bytes[at..].windows(6).position(|w| w == b"endobj")?;
        Some(bytes[at..at + end].to_vec())
    }
    let extra = ["/VP [5 0 R] /Annots [7 0 R]", "/VP [5 0 R] /Annots [7 0 R]"];
    let bodies = [VP, MEASURE, ANNOT];
    let original = pdf(extra, &bodies);
    let mut s = session(extra, &bodies);
    s.page_ops_mut().scale_pages(&[0], &double()).unwrap();

    let (full, _) = s.to_full_bytes(&SaveOptions::identity()).unwrap();
    for n in [4, 5, 6, 7] {
        assert_eq!(slice(&full, n), slice(&original, n), "object {n}, full");
    }
    let (inc, _) = s.to_incremental_bytes(&SaveOptions::identity()).unwrap();
    assert_eq!(&inc[..original.len()], &original[..]);
    for n in [4, 5, 6, 7] {
        assert_eq!(
            slice(&inc[original.len()..], n),
            None,
            "object {n}, incremental"
        );
    }
}
