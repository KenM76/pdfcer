//! The verbs that moved onto the generic annotation and text handles
//! (Pass 945.3, 945.4) refuse with the same `EditError` variants as before the move.

use pdfcer_core::edit::{AnnotationGroupError, EditError, EditSession, GroupNesting, MarkerStyle};
use pdfcer_forms::annot_author::Color;
use pdfcer_forms::annot_author::restyle::StyleEdit;
use pdfcer_forms::formclip::{FieldCopyNaming, FieldSetPastePolicy, PasteTooltip};
use pdfcer_forms::richtext::FlatText;
use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use pdfcer_vector::{
    GroupError, Matrix, StackMove, StrokeStyle, TransformOptions, VectorEditError,
};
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
    let depth = s.history().undo_depth();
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
    assert_eq!(
        s.history().undo_depth(),
        depth,
        "a refusal pushes no command"
    );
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

fn form_session(name: &str) -> EditSession {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/forms")
        .join(name);
    EditSession::new(Document::load(&path).expect("load fixture"))
}

fn vector_session() -> EditSession {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/synthetic/vector/paths.pdf");
    EditSession::new(Document::load(&path).expect("load fixture"))
}

#[test]
fn form_verbs_refuse_with_field_not_found_and_their_own_variants() {
    let mut s = form_session("field-set-form.pdf");
    let depth = s.history().undo_depth();
    let r = s.forms().copy_fields(&["nope"]);
    assert!(matches!(r, Err(EditError::FieldNotFound { .. })), "{r:?}");
    let r = s.forms_mut().turn_widget("nope", 0, 10.0);
    assert!(matches!(r, Err(EditError::FieldNotFound { .. })), "{r:?}");
    let r = s.forms_mut().move_widget_to_field("nope", 0, "Total");
    assert!(matches!(r, Err(EditError::FieldNotFound { .. })), "{r:?}");
    let r = s
        .forms_mut()
        .fill_rich_text_field_runs("nope", &[], FlatText::default());
    assert!(matches!(r, Err(EditError::FieldNotFound { .. })), "{r:?}");
    let r = s.forms_mut().turn_widget("Qty", 0, f64::NAN);
    assert!(
        matches!(
            r,
            Err(EditError::ResizeFactorInvalid {
                axis: "degrees",
                ..
            })
        ),
        "{r:?}"
    );
    assert_eq!(
        s.history().undo_depth(),
        depth,
        "a refusal pushes no command"
    );
}

#[test]
fn paste_fields_each_refuses_a_placement_count_mismatch() {
    let mut s = form_session("field-set-form.pdf");
    let set = s.forms().copy_fields(&["Qty", "Total"]).expect("copy");
    let policy = FieldSetPastePolicy::NewFields {
        names: None,
        naming: FieldCopyNaming::ContinueNumber,
        tooltip: PasteTooltip::Declined,
        copy_value: false,
        copy_actions: false,
    };
    let r = s
        .forms_mut()
        .paste_fields_each(&set, &[(0, (0.0, 0.0))], &policy);
    assert!(
        matches!(
            r,
            Err(EditError::PastePlacementsCount {
                fields: 2,
                placements: 1
            })
        ),
        "{r:?}"
    );
}

#[test]
fn object_group_restack_and_style_verbs_refuse_with_their_variants() {
    let mut s = vector_session();
    let depth = s.history().undo_depth();
    let r = s.objects_mut().group_objects(99, &[0]);
    assert!(
        matches!(r, Err(EditError::PageOutOfRange { index: 99, .. })),
        "{r:?}"
    );
    let r = s.objects_mut().group_objects(0, &[]);
    assert!(
        matches!(r, Err(EditError::Group(GroupError::NoObjects))),
        "{r:?}"
    );
    let r = s.objects_mut().ungroup_form(0, 999);
    assert!(
        matches!(
            r,
            Err(EditError::Group(GroupError::Edit(
                VectorEditError::ObjectOutOfRange { index: 999, .. }
            )))
        ),
        "{r:?}"
    );
    let r = s
        .objects_mut()
        .restack_objects(99, &[0], StackMove::Forward);
    assert!(
        matches!(r, Err(EditError::PageOutOfRange { index: 99, .. })),
        "{r:?}"
    );
    let bad = StrokeStyle {
        width: Some(-1.0),
        ..Default::default()
    };
    let r = s.objects_mut().set_object_stroke_style(0, &[0], &bad);
    assert!(
        matches!(
            r,
            Err(EditError::VectorEdit(
                VectorEditError::InvalidStrokeStyle { .. }
            ))
        ),
        "{r:?}"
    );
    assert_eq!(
        s.history().undo_depth(),
        depth,
        "a refusal pushes no command"
    );
}

#[test]
fn in_form_object_verbs_refuse_with_form_leaf_out_of_range() {
    let mut s = vector_session();
    let opts = TransformOptions::default();
    let r = s.objects_mut().copy_objects_in_form(0, &[]);
    assert!(
        matches!(r, Err(EditError::FormLeafOutOfRange { index: 0, count: 0 })),
        "{r:?}"
    );
    let r = s.objects_mut().group_objects_in_form(0, &[]);
    assert!(
        matches!(r, Err(EditError::Group(GroupError::NoObjects))),
        "{r:?}"
    );
    let r = s.objects_mut().ungroup_form_in_form(0, 999);
    assert!(
        matches!(r, Err(EditError::FormLeafOutOfRange { index: 999, .. })),
        "{r:?}"
    );
    let r = s
        .objects_mut()
        .set_object_paint_in_form(0, &[999], None, None);
    assert!(
        matches!(r, Err(EditError::FormLeafOutOfRange { index: 999, .. })),
        "{r:?}"
    );
    let r = s
        .objects_mut()
        .set_object_stroke_style_in_form(0, &[999], &StrokeStyle::default());
    assert!(
        matches!(r, Err(EditError::FormLeafOutOfRange { index: 999, .. })),
        "{r:?}"
    );
    let r = s
        .objects_mut()
        .transform_objects_in_form(0, &[], Matrix::IDENTITY, opts);
    assert!(
        matches!(r, Err(EditError::FormLeafOutOfRange { index: 0, count: 0 })),
        "{r:?}"
    );
    let r = s.objects_mut().transform_objects_each_in_form(0, &[], opts);
    assert!(
        matches!(r, Err(EditError::FormLeafOutOfRange { index: 0, count: 0 })),
        "{r:?}"
    );
}

#[test]
fn paste_refuses_through_the_session_host_with_its_variants() {
    let mut s = vector_session();
    let clip = s.objects().copy_objects(0, &[0]).expect("copy");
    let depth = s.history().undo_depth();
    let r = s.objects_mut().paste_objects_on_layer(
        0,
        &clip,
        Matrix::IDENTITY,
        Some(ObjId::new(9_999, 0)),
    );
    assert!(matches!(r, Err(EditError::LayerNotFound { .. })), "{r:?}");
    let r = s.objects_mut().paste_objects(99, &clip, Matrix::IDENTITY);
    assert!(
        matches!(r, Err(EditError::PageOutOfRange { index: 99, .. })),
        "{r:?}"
    );
    assert_eq!(
        s.history().undo_depth(),
        depth,
        "a refusal pushes no command"
    );
}

#[test]
fn signing_queries_see_the_signatures_of_the_session() {
    use pdfcer_sign::signature::{SaveMode, SignatureImpact};
    let unsigned = session();
    assert_eq!(unsigned.signing().signature_census().signatures, 0);
    assert_eq!(
        unsigned
            .signing()
            .signature_impact_of_save(SaveMode::FullRewrite),
        SignatureImpact::None
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/signature/signed-full-coverage.pdf");
    let signed = EditSession::new(Document::load(&path).expect("load fixture"));
    assert!(signed.signing().signature_census().any());
    assert_ne!(
        signed
            .signing()
            .signature_impact_of_save(SaveMode::FullRewrite),
        SignatureImpact::None
    );
}
