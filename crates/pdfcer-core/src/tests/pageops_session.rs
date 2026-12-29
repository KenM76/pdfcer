#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)] // test code: a failed lookup should fail the test loudly

use super::support::build_pdf;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::Object;
use pdfcer_model::view::DocumentView;
use pdfcer_pageops::extract;

#[test]
fn extract_from_a_session_with_an_authored_annotation_survives_byte_exact_x5() {
    // The X5 discharge: a DocumentView over an editing session that has
    // authored an appearance must read that appearance's staged span
    // through `authored_source()` (base ++ staging), not the base bytes
    // alone. If the view were built over the base bytes, the authored
    // span would read off the end and stage as EMPTY — the silent
    // failure the DocumentView assertion was written to catch.
    use crate::edit::EditSession;
    use pdfcer_forms::annot_author::{Color, MarkupSpec};
    use pdfcer_model::page_tree::Rect;

    let doc = build_pdf(&[
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 300] \
             /Resources << >> >>",
        ),
        (3, "<< /Type /Page /Parent 2 0 R >>"),
    ]);
    let mut session = EditSession::new(doc);
    let spec = MarkupSpec::Square {
        rect: Rect {
            llx: 20.0,
            lly: 20.0,
            urx: 120.0,
            ury: 70.0,
        },
        border: Some(Color::Rgb(1.0, 0.0, 0.0)),
        interior: None,
        border_width: 2.0,
        border_effect: None,
    };
    let expected = pdfcer_forms::annot_author::build_appearance(&spec).ap_content;
    session.annotations_mut().add_markup(0, &spec).unwrap();

    // Build the view over the SESSION (its overlay graph + combined
    // authored source), then extract page 0.
    let source = session.authored_source();
    let version = session.document().version();
    let graph = session.graph();
    let view = DocumentView::new(&graph, &source, version);
    let (bytes, report) = extract(&view, &[0]).unwrap();
    assert_eq!(report.pages, 1);

    // The extracted document must carry the annotation AND its
    // appearance content byte-for-byte.
    let out = Document::from_bytes(bytes).unwrap();
    let out_pages = pdfcer_model::page_tree::pages(&out).unwrap();
    let annots = pdfcer_annot::annot::page_annotations(&out, out_pages[0].id);
    assert_eq!(annots.len(), 1, "the authored annotation was copied");
    let pdfcer_annot::annot::Appearance::Normal { stream_id } = &annots[0].appearance else {
        panic!(
            "expected a usable normal appearance, got {:?}",
            annots[0].appearance
        );
    };
    let Some(Object::Stream(stream)) = out.value(stream_id.unwrap()) else {
        panic!("appearance stream missing after extract");
    };
    let raw = stream.data_span.slice(out.bytes()).unwrap();
    let decoded = pdfcer_model::filters::decode_stream(&stream.dict, raw).unwrap();
    assert_eq!(
        decoded, expected,
        "the authored appearance must survive extract byte-exact (X5)"
    );
}
