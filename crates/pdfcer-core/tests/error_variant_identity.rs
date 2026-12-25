//! The verbs that moved onto the generic annotation and text handles
//! (Pass 945.3) refuse with the same `EditError` variants as before the move.

use pdfcer_core::edit::{
    AnnotationGroupError, EditError, EditSession, GroupNesting, MarkerStyle, StyleEdit,
};
use pdfcer_forms::annot_author::Color;
use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use std::collections::BTreeSet;
use std::path::Path;

fn session_of(name: &str) -> EditSession {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/annot")
        .join(name);
    EditSession::new(Document::load(&path).expect("load fixture"))
}

fn session() -> EditSession {
    session_of("no-ap-circle.pdf")
}

/// Object 4 of `no-ap-circle.pdf` and of `blend-mode-highlight.pdf`: the
/// fixture's only annotation.
fn the_annot() -> ObjId {
    ObjId::new(4, 0)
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
    use pdfcer_model::span::ByteSpan;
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

#[test]
fn group_refusal_surfaces_as_annotation_group_no_members() {
    let mut s = session();
    let r = s.annotations_mut().group_annotations(the_annot(), &[]);
    assert!(
        matches!(
            r,
            Err(EditError::AnnotationGroup(
                AnnotationGroupError::NoMembers { .. }
            ))
        ),
        "{r:?}"
    );
}

#[test]
fn restyle_refusals_keep_their_variants() {
    let mut s = session();
    let r = s
        .annotations_mut()
        .set_annot_opacity(the_annot(), StyleEdit::Set(f64::NAN));
    assert!(
        matches!(r, Err(EditError::MarkupOpacityOutOfRange { .. })),
        "{r:?}"
    );
    let r = s
        .annotations_mut()
        .set_marker_style(the_annot(), &MarkerStyle::new(Color::Gray(0.5)));
    assert!(
        matches!(r, Err(EditError::StylePropertyNotApplicable { .. })),
        "{r:?}"
    );
}

#[test]
fn reshape_refusals_keep_their_variants() {
    let mut s = session();
    let r = s
        .annotations_mut()
        .respan_text_markup(the_annot(), &[], None);
    assert!(
        matches!(r, Err(EditError::TextMarkupVerbOnOther { .. })),
        "{r:?}"
    );
    let mut s = session_of("blend-mode-highlight.pdf");
    let r = s
        .annotations_mut()
        .respan_text_markup(the_annot(), &[], None);
    assert!(matches!(r, Err(EditError::EmptyGeometry)), "{r:?}");
}

#[test]
fn form_target_capability_reaches_the_host_form_check() {
    use pdfcer_core::text_edit::{EditError as TextError, EditTarget};
    use pdfcer_model::span::ByteSpan;
    let s = session_of("blend-mode-highlight.pdf");
    let span = ByteSpan { start: 0, len: 1 };
    let r = s
        .text()
        .edit_capability_for(0, span, EditTarget::Form { object: 5 });
    assert!(matches!(r, Err(TextError::NoMatch { .. })), "{r:?}");
}
