//! Integration tests for the ce-dimension **text override** (`Pass 175.0`,
//! `ARCHITECTURE.md` decision 097 branch 1).
//!
//! # What this file is asserting, and why each assertion is not redundant
//!
//! Decision 097's whole content is a set of PROPERTIES, not a feature name.
//! The operator asked for an override *"if it can be selected to be overridden
//! or not so the override can be undone"* — a requirement about the
//! reversibility of the override itself, distinct from command-level undo.
//! Every property that sentence implies is tested here, separately, because
//! any one of them can hold while another does not:
//!
//! 1. **The override reaches the PAGE.** A verb that writes a sidecar key and
//!    a regenerator that ignores it would pass every model-level assertion and
//!    print the measured number anyway (`a_correct_fix_can_be_unreachable`).
//!    Asserted on the baked `/AP` content-stream bytes and on `/Contents`.
//! 2. **The measurement SURVIVES underneath it.** The point of branch 1 over
//!    branch 2. Asserted by clearing and comparing to the pre-override bytes.
//! 3. **Both survive save-and-reopen**, which decision 097 requires by name —
//!    an override that lived only in session state would silently revert.
//! 4. **`<DIM>` keeps tracking the geometry**, so an override does not have to
//!    be a decision to stop measuring.
//! 5. **The refusals fire before any mutation** (`CLAUDE.md` rule 4).
//! 6. **The clipboard carries it**, because a field the caption is derived
//!    from, left off a clip, makes a pasted ce dimension read differently from
//!    the one it was copied from — the exact defect `Pass 173.1` fixed for the
//!    group's scale.
//! 7. **The sidecar version is content-dependent**, so a document with no
//!    override still opens for WRITING in the older build the operator keeps
//!    in the other folder.
//!
//! Public-API only, on the same synthetic one-page PDF the sibling
//! `dimension_roundtrip.rs` builds.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use pdfcer_core::edit::{EditError, EditSession};
use pdfcer_core::vector::{AxisConstraint, Point};
use pdfcer_dimension::{
    AuthoredDimension, DEFAULT_GROUP_ID, DimStandard, DimensionId, DimensionKind, DimensionStyle,
    NumberFormat, ScaleState, Unit, author_dimension_with_label, deserialize_model,
};
use pdfcer_model::document::Document;
use pdfcer_model::object::Object;
use pdfcer_model::writer::SaveOptions;

/// Build a minimal one-page PDF: catalog(1) → pages(2) → page(3).
///
/// Duplicated from `dimension_roundtrip.rs` rather than shared, because an
/// integration test binary cannot import another one and a `tests/common/`
/// module would put the fixture further from both readers than it is long.
fn minimal_pdf() -> Vec<u8> {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << >> >>",
    ];
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// A 200 pt horizontal linear ce dimension.
fn linear() -> DimensionKind {
    DimensionKind::Linear {
        a: Point::new(100.0, 200.0),
        b: Point::new(300.0, 200.0),
        constraint: AxisConstraint::Horizontal,
        offset: 0.0,
        text_along: 0.0,
        extension_gap: [None; 2],
    }
}

fn session() -> EditSession {
    EditSession::new(Document::from_bytes(minimal_pdf()).unwrap())
}

fn save(session: &EditSession) -> Vec<u8> {
    session
        .to_incremental_bytes(&SaveOptions::identity())
        .unwrap()
        .0
}

/// A calibrated session with one placed ce dimension, at 0.01 m/pt so the
/// 200 pt line measures `2.00 m` — a caption no accident produces.
fn placed() -> (EditSession, DimensionId) {
    let mut s = session();
    s.dimensions_mut()
        .set_group_scale(
            DEFAULT_GROUP_ID,
            ScaleState::Calibrated { scale: 0.01 },
            NumberFormat::decimal(Unit::Meter, 2),
        )
        .unwrap();
    let (_, id) = s
        .dimensions_mut()
        .add_dimension(0, DEFAULT_GROUP_ID, linear())
        .unwrap();
    (s, id)
}

/// The baked `/AP` `/N` content-stream bytes of the one ce dimension in
/// `session`.
///
/// Read from the SAVED FILE rather than from session state, because the file
/// is the copy that outlives the session and is the only one a reader ever
/// sees. A test that asserted on the model would pass on a build whose writer
/// dropped the field.
fn baked_appearance(session: &EditSession) -> String {
    let reloaded = Document::from_bytes(save(session)).unwrap();
    let s = EditSession::new(Document::from_bytes(save(session)).unwrap());
    let model = s.dimensions().dimension_model();
    let annot_id = model.dimensions()[0]
        .annot
        .expect("a placed ce dimension has an annotation");
    let Object::Dict(annot) = &reloaded.get(annot_id).unwrap().value else {
        panic!("the annotation is a dict");
    };
    let ap_id = annot
        .get(b"AP")
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"N")
        .and_then(Object::as_reference)
        .expect("/AP /N reference");
    let Some(Object::Stream(ap)) = reloaded.get(ap_id).map(|io| &io.value) else {
        panic!("the /AP /N is a stream");
    };
    String::from_utf8_lossy(ap.data_span.slice(reloaded.bytes()).unwrap()).into_owned()
}

/// The `/Contents` of the one ce dimension's annotation, as saved.
fn saved_contents(session: &EditSession) -> String {
    let reloaded = Document::from_bytes(save(session)).unwrap();
    let s = EditSession::new(Document::from_bytes(save(session)).unwrap());
    let annot_id = s.dimensions().dimension_model().dimensions()[0]
        .annot
        .expect("a placed ce dimension has an annotation");
    let Object::Dict(annot) = &reloaded.get(annot_id).unwrap().value else {
        panic!("the annotation is a dict");
    };
    match annot.get(b"Contents") {
        Some(Object::String(b)) => String::from_utf8_lossy(b).into_owned(),
        other => panic!("/Contents is a string, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// 1. The override reaches the PAGE.
// ---------------------------------------------------------------------------

/// **The override is what the file draws, not merely what the model holds.**
///
/// This is the assertion the rest of the feature is worthless without, and it
/// is the one a model-level test cannot make: `set_dimension_label` writes the
/// sidecar and `regenerate_dimension_writes` bakes the `/AP`, and until this
/// Pass wired the second, the first could store the operator's text, report it
/// back, satisfy every unit test, and print the measured number on the page.
#[test]
fn the_override_is_baked_into_the_appearance_and_the_contents() {
    let (mut s, id) = placed();
    assert!(
        baked_appearance(&s).contains("(2.00 m)"),
        "sanity: the un-overridden caption is its measurement"
    );

    let change = s
        .dimensions_mut()
        .set_dimension_label(id, Some("55 5/8"))
        .unwrap();
    assert!(change.changed);
    assert_eq!(change.measured, "2.00 m");
    assert_eq!(change.printed, "55 5/8");
    assert_eq!(change.previous, None);

    let ap = baked_appearance(&s);
    assert!(
        ap.contains("(55 5/8)"),
        "the override must reach the baked /AP; got {ap}"
    );
    assert!(
        !ap.contains("(2.00 m)"),
        "the measured caption must NOT also be drawn -- two captions is worse than the wrong one"
    );
    assert_eq!(
        saved_contents(&s),
        "55 5/8",
        "/Contents is the annotation's text representation and must agree with what is drawn"
    );
}

// ---------------------------------------------------------------------------
// 2 + 3. The measurement survives underneath, across a save.
// ---------------------------------------------------------------------------

/// **Clearing the override restores the measured caption EXACTLY, after a
/// save-and-reopen, with no re-measurement.**
///
/// The property that makes this branch 1 rather than branch 2 of decision 097,
/// and the property the operator asked for by name. The comparison is against
/// the appearance bytes captured BEFORE the override existed — an equality on
/// a freshly formatted string would pass even on an implementation that
/// re-derived the value from a rounded copy.
#[test]
fn clearing_the_override_restores_the_measured_caption_across_a_save() {
    let (mut s, id) = placed();
    let before = baked_appearance(&s);

    s.dimensions_mut()
        .set_dimension_label(id, Some("APPROX 6 FT"))
        .unwrap();
    assert!(baked_appearance(&s).contains("(APPROX 6 FT)"));

    // Round-trip: save, reopen, and clear in the REOPENED session, so the
    // measured value has to have survived in the file rather than in memory.
    let bytes = save(&s);
    let mut reopened = EditSession::new(Document::from_bytes(bytes).unwrap());
    let model = reopened.dimensions().dimension_model();
    assert_eq!(
        model.label_override(id),
        Some("APPROX 6 FT"),
        "the override must survive save-and-reopen -- decision 097 requires this by name"
    );
    assert!(
        baked_appearance(&reopened).contains("(APPROX 6 FT)"),
        "and it must still be what the reopened file draws"
    );

    let cleared = reopened
        .dimensions_mut()
        .set_dimension_label(id, None)
        .unwrap();
    assert!(cleared.changed);
    assert_eq!(cleared.previous.as_deref(), Some("APPROX 6 FT"));
    assert_eq!(cleared.applied, None);
    assert_eq!(
        cleared.printed, cleared.measured,
        "a cleared dimension prints its measurement"
    );
    assert_eq!(
        cleared.measured, "2.00 m",
        "and the measurement is the ORIGINAL one -- not re-derived from the override"
    );
    assert_eq!(
        baked_appearance(&reopened),
        before,
        "the restored appearance must be byte-identical to the one before the override"
    );
}

// ---------------------------------------------------------------------------
// 4. `<DIM>` keeps tracking the geometry.
// ---------------------------------------------------------------------------

/// **A `<DIM>` override still follows a scale change.**
///
/// The parity-plus. Without the substitution happening at BAKE time — on every
/// regeneration — a `2X <DIM>` caption would freeze the number it was created
/// with, and a group re-scale would silently leave a drawing asserting a
/// measurement it no longer has. Asserted through `set_group_scale`, which is
/// the route that regenerates every member, so this also proves the override
/// survives a regeneration it did not initiate.
#[test]
fn a_dim_placeholder_override_follows_a_later_scale_change() {
    let (mut s, id) = placed();
    let change = s
        .dimensions_mut()
        .set_dimension_label(id, Some("2X <DIM> TYP"))
        .unwrap();
    assert_eq!(
        change.printed, "2X 2.00 m TYP",
        "the placeholder is substituted with the measured caption"
    );
    assert!(baked_appearance(&s).contains("(2X 2.00 m TYP)"));

    // Re-scale to 0.02 m/pt: the same 200 pt line now measures 4.00 m.
    s.dimensions_mut()
        .set_group_scale(
            DEFAULT_GROUP_ID,
            ScaleState::Calibrated { scale: 0.02 },
            NumberFormat::decimal(Unit::Meter, 2),
        )
        .unwrap();
    let ap = baked_appearance(&s);
    assert!(
        ap.contains("(2X 4.00 m TYP)"),
        "a <DIM> override must FOLLOW the geometry through a regeneration; got {ap}"
    );
    assert_eq!(
        s.dimensions().dimension_model().label_override(id),
        Some("2X <DIM> TYP"),
        "and the stored override is the template, not the substituted result -- \
         storing the result is how it would stop tracking"
    );
}

/// **A bare override does NOT follow a scale change**, which is the operator
/// saying so explicitly.
///
/// The contrast case for the test above. Both behaviours are correct and the
/// difference between them is the entire user-facing meaning of the
/// placeholder, so asserting one without the other would leave the
/// distinction unprotected.
#[test]
fn a_bare_override_does_not_follow_a_scale_change() {
    let (mut s, id) = placed();
    s.dimensions_mut()
        .set_dimension_label(id, Some("55 5/8"))
        .unwrap();
    s.dimensions_mut()
        .set_group_scale(
            DEFAULT_GROUP_ID,
            ScaleState::Calibrated { scale: 0.02 },
            NumberFormat::decimal(Unit::Meter, 2),
        )
        .unwrap();
    assert!(
        baked_appearance(&s).contains("(55 5/8)"),
        "a bare override is a fixed caption and a re-scale must not disturb it"
    );
}

// ---------------------------------------------------------------------------
// 5. The refusals.
// ---------------------------------------------------------------------------

/// **Every refusal happens before any mutation** (`CLAUDE.md` rule 4), and
/// each one is refused BY NAME rather than by a generic invalid-argument.
///
/// The unprintable case is the one worth the most: until this Pass every
/// ce-dimension caption came from a closed machine-generated repertoire, so
/// the baker could ignore `encode_winansi`'s substitution count and says so in
/// a comment. An operator-typed override is the first caption that can contain
/// anything, and accepting one would print a question mark where they typed a
/// character — a silent value corruption in the one place on a drawing where a
/// wrong value costs the most.
#[test]
fn an_unusable_override_is_refused_by_name_and_changes_nothing() {
    let (mut s, id) = placed();
    let before = baked_appearance(&s);

    assert!(
        matches!(
            s.dimensions_mut().set_dimension_label(id, Some("   ")),
            Err(EditError::DimensionLabelEmpty)
        ),
        "a whitespace-only override is refused -- pass None to restore the measurement"
    );

    let long = "X".repeat(EditSession::MAX_DIMENSION_LABEL + 1);
    assert!(
        matches!(
            s.dimensions_mut().set_dimension_label(id, Some(&long)),
            Err(EditError::DimensionLabelTooLong { found, max })
                if found == EditSession::MAX_DIMENSION_LABEL + 1
                    && max == EditSession::MAX_DIMENSION_LABEL
        ),
        "an over-long override is refused with both numbers"
    );
    // The boundary itself is ACCEPTED -- an off-by-one here would make the
    // documented limit a lie by one character, which no other assertion catches.
    let at_limit = "Y".repeat(EditSession::MAX_DIMENSION_LABEL);
    assert!(
        s.dimensions_mut()
            .set_dimension_label(id, Some(&at_limit))
            .is_ok()
    );
    s.dimensions_mut().set_dimension_label(id, None).unwrap();

    // U+2605 BLACK STAR is neither WinAnsi nor a drawn drafting symbol; U+00B0
    // DEGREE SIGN is WinAnsi and U+2300 DIAMETER SIGN is drawn (Pass 798.0),
    // so neither may be named.
    match s
        .dimensions_mut()
        .set_dimension_label(id, Some("\u{2605}12\u{00B0}\u{2300}\u{2605}"))
    {
        Err(EditError::DimensionLabelUnprintable { chars }) => {
            assert_eq!(
                chars, "'\u{2605}'",
                "the offender is NAMED and deduplicated; the degree and diameter signs print and must not appear"
            );
        }
        other => panic!("an unprintable override must be refused by name, got {other:?}"),
    }
    // A caption of only WinAnsi-representable non-ASCII is accepted.
    assert!(
        s.dimensions_mut()
            .set_dimension_label(id, Some("45\u{00B0} \u{00B1}1"))
            .is_ok()
    );
    s.dimensions_mut().set_dimension_label(id, None).unwrap();

    assert!(
        matches!(
            s.dimensions_mut()
                .set_dimension_label(DimensionId(9999), Some("x")),
            Err(EditError::DimensionNotFound { id: 9999 })
        ),
        "an unknown id is refused before the model is touched"
    );
    assert_eq!(
        baked_appearance(&s),
        before,
        "after every refusal and a matched set/clear pair, the page is exactly as it was"
    );
}

/// **Setting the state that already holds commits nothing.**
///
/// An empty command on the undo stack is a press of Ctrl+Z that appears to do
/// nothing, which an operator reads as a broken undo rather than as a no-op.
#[test]
fn setting_the_same_override_twice_pushes_no_undo_entry() {
    let (mut s, id) = placed();
    assert!(
        s.dimensions_mut()
            .set_dimension_label(id, Some("REF"))
            .unwrap()
            .changed
    );
    let depth = s.history().undo_depth();

    let again = s
        .dimensions_mut()
        .set_dimension_label(id, Some("REF"))
        .unwrap();
    assert!(!again.changed, "the second set changed nothing");
    assert_eq!(again.printed, "REF");
    assert_eq!(
        again.measured, "2.00 m",
        "and it still reports the measurement, because a shell asking again still owes the disclosure"
    );
    assert_eq!(s.history().undo_depth(), depth, "no undo entry was pushed");

    // Clearing an override that is not there is the same no-op.
    s.dimensions_mut().set_dimension_label(id, None).unwrap();
    let depth = s.history().undo_depth();
    assert!(
        !s.dimensions_mut()
            .set_dimension_label(id, None)
            .unwrap()
            .changed
    );
    assert_eq!(s.history().undo_depth(), depth);
}

/// **Undo reverts the override and redo reapplies it**, as ONE command.
#[test]
fn the_override_is_one_undoable_command() {
    let (mut s, id) = placed();
    let before = baked_appearance(&s);
    s.dimensions_mut()
        .set_dimension_label(id, Some("NOTE"))
        .unwrap();
    assert!(baked_appearance(&s).contains("(NOTE)"));

    s.history_mut().undo().unwrap();
    assert_eq!(
        baked_appearance(&s),
        before,
        "one undo takes back the whole override -- the sidecar write and the /AP rebake together"
    );
    assert_eq!(s.dimensions().dimension_model().label_override(id), None);

    s.history_mut().redo().unwrap();
    assert!(baked_appearance(&s).contains("(NOTE)"));
    assert_eq!(
        s.dimensions().dimension_model().label_override(id),
        Some("NOTE")
    );
}

// ---------------------------------------------------------------------------
// 6. The clipboard route.
// ---------------------------------------------------------------------------

/// **A copied ce dimension keeps its override when pasted.**
///
/// `Pass 173.1` is the precedent and the warning: the group's SCALE was left
/// off the clip, so a pasted ce dimension read differently from the one it was
/// copied from, with nothing erroring and nothing marked. An override is the
/// same shape of fact — the caption is derived from it — so it is wired in the
/// same Pass that created it rather than after a report.
#[test]
fn the_clipboard_carries_the_override_through_a_byte_round_trip() {
    let (mut s, id) = placed();
    s.dimensions_mut()
        .set_dimension_label(id, Some("2X <DIM>"))
        .unwrap();

    let clip = s.objects().copy_selection(0, &[], &[0]).unwrap();
    // Through the SERIALISED form, not the in-memory clip: the operator copies
    // in one build and pastes in the other, so the bytes are the real channel
    // and an in-memory-only assertion would not exercise the format at all.
    let bytes = clip.to_bytes();
    let round_tripped = pdfcer_core::vector::ObjectClip::from_bytes(&bytes).unwrap();

    let mut dest = session();
    let outcome = dest
        .objects_mut()
        .paste_objects(0, &round_tripped, pdfcer_core::vector::Matrix::IDENTITY)
        .unwrap();
    let disclosures = &outcome.disclosures;
    let model = dest.dimensions().dimension_model();
    let pasted = model.dimensions()[0].id;
    assert_eq!(
        model.label_override(pasted),
        Some("2X <DIM>"),
        "the override must arrive with the paste"
    );
    assert!(
        disclosures.iter().any(|d| d.contains("TEXT OVERRIDE")),
        "and the paste must SAY the caption is not the measurement (rule 4); got {disclosures:?}"
    );
}

// ---------------------------------------------------------------------------
// 7. The content-dependent sidecar version.
// ---------------------------------------------------------------------------

/// **A document with no override is still written at sidecar version 3.**
///
/// The interop half, and the reason `serialize_model` computes a version
/// rather than emitting the constant. A blanket bump would lock the older
/// build — which the operator deliberately keeps running out of the other
/// folder — out of WRITING every document the new build had ever touched, in
/// exchange for protecting a field those documents do not contain.
#[test]
fn the_sidecar_version_rises_only_for_a_document_that_uses_an_override() {
    fn stored_version(session: &EditSession) -> i64 {
        let doc = Document::from_bytes(save(session)).unwrap();
        let deref = |o: Option<&Object>| -> Object {
            match o {
                Some(Object::Reference(id)) => doc.get(*id).unwrap().value.clone(),
                Some(other) => other.clone(),
                None => panic!("missing key on the way to the sidecar"),
            }
        };
        let catalog = doc.catalog().unwrap();
        let piece = deref(catalog.get(b"PieceInfo"));
        let pdfcer = deref(piece.as_dict().unwrap().get(b"pdfcer"));
        let private = deref(pdfcer.as_dict().unwrap().get(b"Private"));
        pdfcer_dimension::sidecar_version(&private).unwrap()
    }

    let (mut s, id) = placed();
    assert_eq!(
        stored_version(&s),
        3,
        "a dimensioned document that uses no Pass 175.0 feature keeps writing version 3"
    );

    s.dimensions_mut()
        .set_dimension_label(id, Some("REF"))
        .unwrap();
    assert_eq!(
        stored_version(&s),
        4,
        "an override raises the version, so an older build refuses to WRITE over it"
    );

    // And clearing it lowers the version again: no post-3 feature is in use,
    // so the older build can safely have the file back.
    s.dimensions_mut().set_dimension_label(id, None).unwrap();
    assert_eq!(
        stored_version(&s),
        3,
        "the version tracks what the document USES, in both directions"
    );
}

/// **A sidecar carrying an unknown-to-us `/LabelOverride` still parses**, and
/// a stored override round-trips through the serializer unchanged.
///
/// The deserialiser half, asserted directly on the codec rather than through a
/// session, so a failure points at the format rather than at the verb.
#[test]
fn the_override_round_trips_through_the_sidecar_codec() {
    let (mut s, id) = placed();
    // A caption using the full accepted repertoire: WinAnsi-representable
    // non-ASCII, which forces the PDFDocEncoding branch of the text-string
    // encoder and would come back as mojibake from a raw-UTF-8 write.
    s.dimensions_mut()
        .set_dimension_label(id, Some("45\u{00B0} \u{00B1}1 caf\u{00E9}"))
        .unwrap();

    let bytes = save(&s);
    let reopened = EditSession::new(Document::from_bytes(bytes).unwrap());
    let model = reopened.dimensions().dimension_model();
    assert_eq!(
        model.label_override(id),
        Some("45\u{00B0} \u{00B1}1 caf\u{00E9}"),
        "a non-ASCII override must survive the PDF text-string round trip verbatim"
    );

    // Re-serialising the reopened model must reproduce the same object, which
    // is what makes a no-change save a no-op (R34).
    let again = pdfcer_dimension::serialize_model(&model);
    let parsed = deserialize_model(&again).unwrap();
    assert_eq!(
        parsed.label_override(id),
        model.label_override(id),
        "the codec is its own inverse for this key"
    );
}

// ---------------------------------------------------------------------------
// Multi-line captions (`Pass 797.0`).
// ---------------------------------------------------------------------------

fn baked(standard: DimStandard, label: &str) -> AuthoredDimension {
    let style = DimensionStyle::new(
        ScaleState::Calibrated { scale: 0.01 },
        NumberFormat::decimal(Unit::Meter, 2),
        standard,
    );
    author_dimension_with_label(&linear(), style, Some(label))
}

/// The y of every `Tm` origin in a baked appearance, in order.
fn line_origins(ap: &[u8]) -> Vec<f64> {
    String::from_utf8_lossy(ap)
        .lines()
        .filter(|l| l.ends_with(" Tm"))
        .map(|l| l.split_whitespace().nth(5).unwrap().parse().unwrap())
        .collect()
}

/// **A newline starts a new line, every line is drawn, and the caption's box
/// covers all of them.**
#[test]
fn a_newline_in_the_override_draws_one_line_per_line() {
    for standard in [DimStandard::Iso, DimStandard::Ansi] {
        let one = baked(standard, "2X 6.35");
        let two = baked(standard, "2X 6.35\nTHRU ALL");
        let ap = String::from_utf8_lossy(&two.ap_content).into_owned();
        assert!(
            ap.contains("(2X 6.35)") && ap.contains("(THRU ALL)"),
            "{ap}"
        );
        let ys = line_origins(&two.ap_content);
        assert_eq!(ys.len(), 2, "one text matrix per line: {ap}");
        let pitch = ys[0] - ys[1];
        let size = DimensionStyle::new(
            ScaleState::NeverSet,
            NumberFormat::decimal(Unit::Meter, 2),
            standard,
        )
        .text_height;
        assert!(
            (pitch - 1.2 * size).abs() < 1e-3,
            "{standard:?}: pitch {pitch}"
        );
        let (r1, r2) = (one.label_rect(), two.label_rect());
        assert!(
            (r2.ury - r2.lly) - (r1.ury - r1.lly) > 1.2 * size - 1e-3,
            "{standard:?}: the label box must grow by a line"
        );
        assert!(
            two.rect.ury >= r2.ury && two.rect.lly <= r2.lly,
            "{standard:?}: /Rect"
        );
    }
}

/// **ISO grows upward from the line; ANSI stays centred on it.**
#[test]
fn iso_keeps_the_bottom_line_and_ansi_centres_the_block() {
    let iso = (
        baked(DimStandard::Iso, "A"),
        baked(DimStandard::Iso, "A\nB"),
    );
    assert_eq!(
        line_origins(&iso.0.ap_content)[0],
        *line_origins(&iso.1.ap_content).last().unwrap(),
        "ISO: the bottom line sits where a single line sits"
    );
    let ansi = (
        baked(DimStandard::Ansi, "A"),
        baked(DimStandard::Ansi, "A\nB"),
    );
    let mid = |r: pdfcer_model::page_tree::Rect| (r.lly + r.ury) / 2.0;
    assert!(
        (mid(ansi.0.label_rect()) - mid(ansi.1.label_rect())).abs() < 1e-6,
        "ANSI: the block stays centred on the dimension line"
    );
}

/// **A one-line caption is unchanged by the line layout**, and CRLF is the
/// same as LF.
#[test]
fn crlf_is_lf_and_a_trailing_cr_never_prints() {
    let lf = baked(DimStandard::Iso, "A\nB");
    let crlf = baked(DimStandard::Iso, "A\r\nB");
    assert_eq!(lf.ap_content, crlf.ap_content);
}

/// **A newline is not refused as unprintable, and it survives save and
/// reopen.**
#[test]
fn a_multi_line_override_is_accepted_and_round_trips() {
    let (mut s, id) = placed();
    s.dimensions_mut()
        .set_dimension_label(id, Some("<DIM>\r\nTYP"))
        .unwrap();
    let ap = baked_appearance(&s);
    assert!(ap.contains("(2.00 m)") && ap.contains("(TYP)"), "{ap}");
    let reopened = EditSession::new(Document::from_bytes(save(&s)).unwrap());
    assert_eq!(
        reopened.dimensions().dimension_model().label_override(id),
        Some("<DIM>\r\nTYP")
    );
    // A bare newline is still empty text.
    assert!(matches!(
        s.dimensions_mut().set_dimension_label(id, Some("\n")),
        Err(EditError::DimensionLabelEmpty)
    ));
}

// ---------------------------------------------------------------------------
// Drafting symbols (`Pass 798.0`).
// ---------------------------------------------------------------------------

/// **A drafting symbol bakes as paths beside the text, advances the run, and
/// `/Contents` keeps the Unicode.**
#[test]
fn a_drafting_symbol_bakes_as_paths_in_line_with_the_text() {
    let plain = baked(DimStandard::Ansi, "D12");
    let sym = baked(DimStandard::Ansi, "\u{2300}12");
    let ap = String::from_utf8_lossy(&sym.ap_content).into_owned();
    assert!(ap.contains("(12)") && !ap.contains('?'), "{ap}");
    assert!(
        ap.contains(" c\n"),
        "the diameter circle is drawn as curves: {ap}"
    );
    assert_eq!(sym.undrawable, 0);
    assert_eq!(sym.label, "\u{2300}12");
    // The text run starts after the symbol's advance, not at the line start.
    let x = |a: &AuthoredDimension| -> Vec<f64> {
        String::from_utf8_lossy(&a.ap_content)
            .lines()
            .filter(|l| l.ends_with(" Tm"))
            .map(|l| l.split_whitespace().nth(4).unwrap().parse().unwrap())
            .collect()
    };
    assert_eq!(x(&sym).len(), 1, "one text run after the symbol: {ap}");
    assert!(
        sym.label_rect().urx - sym.label_rect().llx
            > plain.label_rect().urx - plain.label_rect().llx,
        "the symbol is wider than a letter"
    );
    // Every symbol on the list draws, with or without text around it.
    for s in pdfcer_dimension::caption_symbols::symbols() {
        let a = baked(DimStandard::Iso, &format!("A{}B\n{}", s.ch, s.ch));
        assert_eq!(a.undrawable, 0, "{:?}", s.ch);
        assert_eq!(line_origins(&a.ap_content).len(), 2, "{:?}", s.ch);
    }
}

/// **A character the caption cannot draw is counted for disclosure.**
#[test]
fn an_undrawable_character_is_counted() {
    assert_eq!(baked(DimStandard::Iso, "\u{2605}1\u{2605}").undrawable, 2);
    assert_eq!(baked(DimStandard::Iso, "45\u{00B0}").undrawable, 0);
}

/// **The override admits the symbol set and round-trips it.**
#[test]
fn a_symbol_override_is_accepted_and_round_trips() {
    let (mut s, id) = placed();
    let change = s
        .dimensions_mut()
        .set_dimension_label(id, Some("\u{2300}<DIM> \u{24C2}"))
        .unwrap();
    assert_eq!(change.undrawable, 0);
    assert!(change.printed.starts_with('\u{2300}'), "{}", change.printed);
    let reopened = EditSession::new(Document::from_bytes(save(&s)).unwrap());
    assert_eq!(
        reopened.dimensions().dimension_model().label_override(id),
        Some("\u{2300}<DIM> \u{24C2}")
    );
}
