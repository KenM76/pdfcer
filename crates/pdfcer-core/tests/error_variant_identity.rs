//! The verbs that moved onto the generic annotation and text handles
//! (Pass 945.3) refuse with the same `EditError` variants as before the move.

use pdfcer_core::annot_author::Color;
use pdfcer_core::document::Document;
use pdfcer_core::edit::{EditError, EditSession, GroupNesting, MarkerStyle, StyleEdit};
use pdfcer_core::object::ObjId;
use std::collections::BTreeSet;
use std::path::Path;

fn session() -> EditSession {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/annot/no-ap-circle.pdf");
    EditSession::new(Document::load(&path).expect("load fixture"))
}

fn missing() -> ObjId {
    ObjId::new(9_999, 0)
}

#[test]
fn group_verbs_refuse_with_annotation_not_found() {
    let mut s = session();
    let depth = s.undo_depth();
    let r = s.annotations_mut().group_annotations(missing(), &[]);
    assert!(
        matches!(r, Err(EditError::AnnotationNotFound { .. })),
        "{r:?}"
    );
    let r = s
        .annotations_mut()
        .merge_annotation_groups(missing(), &[], GroupNesting::Flat);
    assert!(
        matches!(r, Err(EditError::AnnotationNotFound { .. })),
        "{r:?}"
    );
    let r = s.annotations_mut().ungroup_annotations(missing());
    assert!(
        matches!(r, Err(EditError::AnnotationNotFound { .. })),
        "{r:?}"
    );
    assert_eq!(s.undo_depth(), depth, "a refusal pushes no command");
}

#[test]
fn restyle_verbs_refuse_with_annotation_not_found() {
    let mut s = session();
    let r = s
        .annotations_mut()
        .set_annot_opacity(missing(), StyleEdit::Set(0.5));
    assert!(
        matches!(r, Err(EditError::AnnotationNotFound { .. })),
        "{r:?}"
    );
    let r = s
        .annotations_mut()
        .set_marker_style(missing(), &MarkerStyle::new(Color::Gray(0.5)));
    assert!(
        matches!(r, Err(EditError::AnnotationNotFound { .. })),
        "{r:?}"
    );
    let r = s.annotations().marker_color(missing());
    assert!(
        matches!(r, Err(EditError::AnnotationNotFound { .. })),
        "{r:?}"
    );
}

#[test]
fn respan_and_preview_refuse_with_annotation_not_found() {
    let mut s = session();
    let r = s.annotations_mut().respan_text_markup(missing(), &[], None);
    assert!(
        matches!(r, Err(EditError::AnnotationNotFound { .. })),
        "{r:?}"
    );
    let r = s.annotations().free_text_note_preview(missing(), "x");
    assert!(
        matches!(r, Err(EditError::AnnotationNotFound { .. })),
        "{r:?}"
    );
}

#[test]
fn snap_geometry_refuses_a_missing_page_with_page_out_of_range() {
    let s = session();
    let r = s.annotations().markup_snap_geometry(99, &BTreeSet::new());
    assert!(matches!(r, Err(EditError::PageOutOfRange { .. })), "{r:?}");
}

#[test]
fn text_queries_refuse_with_the_text_edit_variants() {
    use pdfcer_core::span::ByteSpan;
    let s = session();
    let span = ByteSpan { start: 0, len: 1 };
    let r = s.text().edit_capability(99, span);
    assert!(
        matches!(r, Err(pdfcer_core::text_edit::EditError::PageIndex(99))),
        "{r:?}"
    );
    let r = s.text().block_at_point(99, 0.0, 0.0);
    assert!(
        matches!(r, Err(pdfcer_core::text_edit::BlockEditError::Block(_))),
        "{r:?}"
    );
}
