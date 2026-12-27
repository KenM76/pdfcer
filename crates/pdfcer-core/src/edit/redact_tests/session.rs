//! Marks through the session: census, rejection, apply, full rewrite.

use super::*;

/// [`redaction_marks`] must locate a mark on the right page and report a
/// usable rect, because the GUI's review list addresses marks by object
/// id and navigates by the page index this reports. A wrong page index
/// would send an operator to review a mark that is somewhere else.
#[test]
fn the_census_locates_each_mark_with_its_page_and_rect() {
    let marked = mark_and_save(&redactable_pdf());
    let doc = Document::from_bytes(marked).unwrap();
    let marks = redaction_marks(&doc);
    assert_eq!(marks.len(), 1);
    let mark = marks[0];
    assert_eq!(mark.page_index, 0);
    let [llx, lly, urx, ury] = mark.rect.expect("a search mark carries a /Rect");
    assert!(
        urx > llx && ury > lly,
        "the rect must be normalised to a positive-size box: {:?}",
        mark.rect
    );
    assert_eq!(marks.len(), count_redaction_marks(&doc));
}

#[test]
fn apply_removes_redacted_text_from_the_whole_saved_file() {
    let marked = mark_and_save(&redactable_pdf());
    let doc = Document::from_bytes(marked).unwrap();
    assert_eq!(count_redaction_marks(&doc), 1);

    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();

    // ABSENCE PROOF: "SECRET" appears nowhere in the raw saved bytes...
    assert!(
        !contains(&out, b"SECRET"),
        "redacted text 'SECRET' survived in the raw saved bytes"
    );
    // ...and nowhere in any decoded content stream.
    let back = Document::from_bytes(out.clone()).unwrap();
    let decoded = all_decoded_content(&back);
    assert!(
        !contains(&decoded, b"SECRET"),
        "redacted text 'SECRET' survived in a decoded content stream"
    );
    // The mark itself is gone, and the surviving text remains.
    assert_eq!(
        count_redaction_marks(&back),
        0,
        "the /Redact mark must be removed"
    );
    assert!(
        contains(&decoded, b"PUBLIC"),
        "un-redacted text 'PUBLIC' must survive"
    );
    assert!(report.glyphs_removed >= 6, "SECRET is 6 glyphs");
    assert!(report.marks_applied >= 1);
}

#[test]
fn surviving_text_stays_positioned_after_a_mid_string_redaction() {
    // Extract the original 'P' of PUBLIC, then the redacted 'P', and
    // assert it did not shift (the advance-preserving TJ compensates
    // for the removed SECRET run).
    let original = Document::from_bytes(redactable_pdf()).unwrap();
    let orig_x = first_glyph_x(&original, 'P').expect("original P");

    let marked = mark_and_save(&redactable_pdf());
    let doc = Document::from_bytes(marked).unwrap();
    let (out, _) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    let back = Document::from_bytes(out).unwrap();
    let new_x = first_glyph_x(&back, 'P').expect("redacted P");

    assert!(
        (orig_x - new_x).abs() < 1.0,
        "PUBLIC's 'P' shifted from {orig_x} to {new_x} after redaction (advance not preserved)"
    );
}

/// Pass 17.1 regression gate: a mark added THIS SESSION is counted.
///
/// This is the confirmed bug of decision 018 §8's `session.document()`
/// audit, and it is the nastiest shape a bug can take — the disclosure
/// whose entire job is to say *"this document has redaction marks you
/// have not applied yet"* was blind to exactly the marks most likely to
/// be forgotten: the ones just made. `count_redaction_marks` took a
/// `&Document`, and the GUI's only caller handed it
/// `session.document()`, the base revision, which by construction cannot
/// carry an unsaved mark.
///
/// The test pins all three states, because only the contrast makes the
/// fix meaningful:
///
/// 1. the BASE still counts 0 (the file on disk really has no mark);
/// 2. the SESSION graph counts 1 (what the operator must be told);
/// 3. after undo the session counts 0 again — proving the census walks
///    object VALUES rather than a counter that edits increment, which is
///    the property that lets it survive save/reload and refuse to lie.
#[test]
fn a_mark_added_this_session_is_counted_over_the_session_graph() {
    use pdfcer_fonts::vartext::Quadding;
    use pdfcer_forms::annot_author::{Quad, RedactSpec};

    let doc = Document::from_bytes(redactable_pdf()).unwrap();
    let mut session = EditSession::new(doc);
    assert_eq!(
        count_redaction_marks(session.document()),
        0,
        "the fixture starts with no marks"
    );

    session
        .redaction_mut()
        .add_redaction(
            0,
            &RedactSpec {
                quads: vec![Quad::from_rect(Rect::from_corners(
                    20.0, 90.0, 120.0, 130.0,
                ))],
                fill: None,
                overlay_text: None,
                quadding: Quadding::Left,
            },
        )
        .unwrap();

    assert_eq!(
        count_redaction_marks(&session.graph()),
        1,
        "a /Redact mark added this session MUST be disclosed — this is the Pass 17.1 bug"
    );
    assert_eq!(
        count_redaction_marks(session.document()),
        0,
        "the base revision is unchanged until the document is saved"
    );

    session
        .history_mut()
        .undo()
        .expect("the mark is one undoable command");
    assert_eq!(
        count_redaction_marks(&session.graph()),
        0,
        "an undone mark is not a pending mark — the census walks values, not a counter"
    );
}

/// A mark can be taken off BEFORE apply, as one undoable command — the
/// per-mark reject that makes a bulk search-and-mark genuinely
/// reviewable (rule 4). Three properties, all of which matter:
///
/// 1. the mark disappears from the census;
/// 2. undo puts it back (so an accidental reject costs nothing);
/// 3. the page's CONTENT is unchanged in both directions — removing a
///    mark is the reverse of marking, never a reverse of redacting, and
///    a build that quietly touched content here would be doing something
///    nobody asked for on the most sensitive path in the app.
#[test]
fn a_mark_can_be_rejected_before_apply_and_the_content_is_untouched() {
    let marked = mark_and_save(&redactable_pdf());
    let doc = Document::from_bytes(marked).unwrap();
    let content_before = all_decoded_content(&doc);
    let mut session = EditSession::new(doc);

    let id = redaction_marks(&session.graph())[0].annot_id;
    session
        .redaction_mut()
        .delete_redaction_mark(id)
        .expect("the mark exists");
    assert_eq!(
        count_redaction_marks(&session.graph()),
        0,
        "a rejected mark must leave the census"
    );

    // The page content is byte-identical: no redaction happened.
    let after = {
        let view = session.view();
        let pages = page_tree::pages_in(view.graph()).unwrap();
        let mut out = Vec::new();
        for page in &pages {
            if let Ok(cs) = ContentStream::from_page(&view, page) {
                out.extend_from_slice(&cs.buf);
            }
        }
        out
    };
    assert_eq!(
        content_before, after,
        "removing a MARK must not change page content — nothing was ever applied"
    );
    assert!(
        contains(&after, b"SECRET"),
        "the covered text was always there and must still be"
    );

    session.history_mut().undo().expect("one undoable command");
    assert_eq!(
        count_redaction_marks(&session.graph()),
        1,
        "undo must put a rejected mark back"
    );
}

/// A stale or wrong object id is refused **by name**, never treated as
/// "delete whatever that is". The review list addresses marks by id, and
/// an id can go stale (a mark already removed, an id from an undone
/// command) — silently deleting some unrelated annotation that inherited
/// the number is the failure this refusal exists to prevent.
#[test]
fn deleting_a_non_mark_is_refused_by_name() {
    let doc = Document::from_bytes(redactable_pdf()).unwrap();
    let mut session = EditSession::new(doc);
    // Object 3 is the page dictionary — a real object, not a mark.
    let err = session
        .redaction_mut()
        .delete_redaction_mark(ObjId::new(3, 0))
        .expect_err("a page is not a redaction mark");
    assert!(
        matches!(err, crate::edit::EditError::NotARedactionMark { .. }),
        "expected a named refusal, got {err:?}"
    );
    // And nothing was mutated by the attempt.
    assert!(!session.history().is_modified());
}

#[test]
fn apply_forces_full_rewrite_dropping_prior_revisions() {
    // `marked` is an incremental save (base revision holds the
    // un-redacted content). Apply full-rewrites from it: the output
    // must carry NO /Prev (single revision) and NOT contain the text.
    let marked = mark_and_save(&redactable_pdf());
    let doc = Document::from_bytes(marked).unwrap();
    let (out, _) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    let back = Document::from_bytes(out.clone()).unwrap();
    assert!(
        back.trailer().get(b"Prev").is_none(),
        "a redaction full rewrite must have no /Prev (no prior revision)"
    );
    assert!(!contains(&out, b"SECRET"));
}
