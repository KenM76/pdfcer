//! Readers outside the layers panel honour an `/OC` value written in place
//! or reached through a reference chain (ISO 32000 §7.3.10, §8.11.3): an
//! annotation, a `BDC /OC` section, an XObject's `/OC`, the OCR layer's
//! in-use test and the annotation burn all agree with the renderer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::flatten_annotations::assemble;
use pdfcer_annot::annot::{Annotation, page_annotations};
use pdfcer_core::edit::EditSession;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::optional_content::optional_content_default_off;
use pdfcer_model::page_tree::pages;
use pdfcer_model::writer::SaveOptions;
use pdfcer_vector::{Matrix, VectorObject, decompose_page};

const OCMD: &str = "<< /Type /OCMD /OCGs [5 0 R] >>";

fn stream(extra: &str, data: &str) -> String {
    format!(
        "<< {extra} /Length {} >>\nstream\n{data}\nendstream",
        data.len()
    )
}

/// Objects, by number:
///  4 content: a path in `/OC /M` (in place), then image `/X`
///  5 group A, OFF by default
///  6 Square, `/OC` an in-place OCMD over A
///  7 its appearance
///  8 image XObject, `/OC` an in-place OCMD over A
///  9 group B, named only in annotation 10's `/VE`
/// 10 Square, `/OC` an in-place OCMD with `/VE [/Not 9 0 R]` and no `/OCGs`
/// 11 the value `5 0 R`: a reference chain to A
/// 12 Square, `/OC 11 0 R`
fn fixture() -> Vec<u8> {
    let ap = "/Type /XObject /Subtype /Form /BBox [0 0 10 10]";
    let image = format!(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray \
         /BitsPerComponent 8 /OC {OCMD}"
    );
    let square = |rect: &str, oc: &str| {
        format!(
            "<< /Type /Annot /Subtype /Square /Rect [{rect}] /F 4 /OC {oc} /AP << /N 7 0 R >> >>"
        )
    };
    assemble(&[
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R 9 0 R] /D << /OFF [5 0 R] >> >> >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R \
             /Resources << /Properties << /M {OCMD} >> /XObject << /X 8 0 R >> >> \
             /Annots [6 0 R 10 0 R 12 0 R] >>"
        ),
        stream("", "/OC /M BDC 0 0 10 10 re f EMC q 20 0 0 20 50 50 cm /X Do Q"),
        "<< /Type /OCG /Name (A) >>".into(),
        square("20 20 60 60", OCMD),
        stream(ap, "1 0 0 rg 0 0 10 10 re f"),
        stream(&image, "x"),
        "<< /Type /OCG /Name (B) >>".into(),
        square("100 20 140 60", "<< /Type /OCMD /VE [/Not 9 0 R] >>"),
        "5 0 R".into(),
        square("100 100 140 140", "11 0 R"),
    ])
}

fn doc() -> Document {
    Document::from_bytes(fixture()).unwrap()
}

fn annot(doc: &Document, n: u32) -> Annotation {
    let page = pages(doc).unwrap()[0].id;
    page_annotations(doc, page)
        .into_iter()
        .find(|a| a.id == Some(ObjId::new(n, 0)))
        .unwrap()
}

/// **Catches:** an annotation model that keeps only a referenced `/OC`, so a
/// membership dictionary written in place leaves the annotation on no layer
/// and it is drawn and snapped to while its group is off.
#[test]
fn an_in_place_annotation_oc_hides_it() {
    let doc = doc();
    let off = optional_content_default_off(&doc);
    let a = annot(&doc, 6);
    assert_eq!(a.oc, None);
    assert!(a.oc_in_place.is_some());
    assert!(a.oc_hidden(&doc, &off));
    assert!(!a.oc_hidden(&doc, &Default::default()), "shown with A on");
}

/// **Catches:** a group test that compares the `/OC` object number against
/// the OFF set without following the chain, so `/OC 11 0 R` with `11 0 obj
/// 5 0 R` and `/OFF [5 0 R]` stays visible.
#[test]
fn a_reference_chain_to_an_off_group_hides_it() {
    let doc = doc();
    let off = optional_content_default_off(&doc);
    assert!(annot(&doc, 12).oc_hidden(&doc, &off));
}

/// **Catches:** a decomposer that resolves `/Properties` and XObject `/OC`
/// values only as references, so content in an in-place membership is
/// counted unresolved and reported visible while the renderer hides it.
#[test]
fn in_place_section_and_xobject_oc_hide_their_objects() {
    let doc = doc();
    let view = doc.view();
    let page = &pages(&doc).unwrap()[0];
    let model = decompose_page(&view, page, Matrix::IDENTITY).unwrap();
    let off = optional_content_default_off(&view);
    assert_eq!(model.diagnostics.oc_unresolved, 0);
    let kinds: Vec<bool> = model
        .objects
        .iter()
        .map(|o| matches!(o, VectorObject::Image(_)))
        .collect();
    assert_eq!(kinds, [false, true], "the path, then the image");
    for o in &model.objects {
        assert!(o.is_hidden_under(&view, &off), "{o:?}");
        assert!(!o.is_hidden_under(&view, &Default::default()));
    }
}

/// **Catches:** an in-use test that reads a membership's `/OCGs` but not its
/// `/VE`, so a group named only in a visibility expression is reported
/// empty and offered for deletion while an annotation still depends on it.
#[test]
fn a_group_named_only_in_a_visibility_expression_is_in_use() {
    let doc = doc();
    assert!(pdfcer_core::layers::group_in_use(
        &doc.view(),
        ObjId::new(9, 0)
    ));
}

fn wrapper_oc(s: &EditSession) -> Object {
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let doc = Document::from_bytes(bytes).unwrap();
    let page = doc.resolved(pages(&doc).unwrap()[0].id).as_dict().cloned();
    let res = page.unwrap().get(b"Resources".as_slice()).cloned().unwrap();
    let xobjs = doc
        .resolve(&res)
        .as_dict()
        .unwrap()
        .get(b"XObject".as_slice());
    let xobjs: Dict = doc.resolve(xobjs.unwrap()).as_dict().cloned().unwrap();
    let wrapper = xobjs
        .iter()
        .find_map(|(k, v)| k.as_bytes().starts_with(b"pdfceAn").then_some(v))
        .and_then(Object::as_reference)
        .unwrap();
    let w = doc.resolved(wrapper).as_dict().cloned().unwrap();
    w.get(b"OC".as_slice()).cloned().unwrap()
}

/// **Catches:** a burn that carries only a referenced `/OC`, so burning an
/// annotation whose membership is written in place puts its appearance on
/// the page unlayered, visible with the group off.
#[test]
fn a_burn_keeps_an_in_place_oc() {
    let mut s = EditSession::new(doc());
    let out = s
        .annotations_mut()
        .flatten_annotations(0, Some(&[ObjId::new(6, 0)]))
        .unwrap();
    assert_eq!(out.layered, 1);
    let Object::Dict(oc) = wrapper_oc(&s) else {
        panic!("the wrapper's /OC is the membership dictionary in place");
    };
    assert_eq!(
        oc.get(b"OCGs".as_slice()),
        Some(&Object::Array(vec![Object::Reference(ObjId::new(5, 0))]))
    );
}
