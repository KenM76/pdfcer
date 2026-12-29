//! The overlay drawn over a redacted region: /IC, /OverlayText, /RO, /Repeat.

use super::*;

/// THE REPORTED DEFECT. `/OverlayText` reached the file and nothing
/// ever drew it: the text was authored into the annotation, the
/// annotation was deleted by apply, and the operator's words were gone
/// with no runtime word about it.
///
/// Asserts BOTH halves, because either alone can pass while the
/// feature is broken — the glyphs can be drawn with no disclosure
/// (rule 4), or the disclosure can be emitted with nothing drawn.
#[test]
fn overlay_text_is_burnt_into_the_page_and_disclosed() {
    let (out, report) =
        apply_marked("/IC [1 0 0] /OverlayText (CLASSIFIED) /Q 1 /DA (/Helv 10 Tf 0 g)");
    let doc = Document::from_bytes(out).unwrap();
    let content = all_decoded_content(&doc);
    assert!(
        contains(&content, b"CLASSIFIED"),
        "overlay text must be drawn into the page content"
    );
    assert_eq!(report.overlay_text_burned, 1);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("overlay text burnt")),
        "the burn-in must be disclosed; notes were {:?}",
        report.notes
    );
    // The redaction itself still happened.
    assert!(!contains(&content, b"SECRET"));
}

/// Table 192's `/IC` row: "if this entry is absent, the interior of
/// the redaction region is left transparent". pdfcer painted BLACK.
///
/// The same shape of defect as painting a `/Separation /None` image
/// (§8.6.6.4): a box that looks like what everyone expects, that the
/// standard says not to paint.
#[test]
fn absent_ic_leaves_the_region_transparent() {
    let (out, report) = apply_marked("");
    let doc = Document::from_bytes(out).unwrap();
    let content = all_decoded_content(&doc);
    assert_eq!(report.overlay_transparent, 1);
    assert_eq!(report.overlay_text_burned, 0);
    assert!(
        !contains(&content, b" re\n"),
        "no /IC means no filled box: content was {:?}",
        String::from_utf8_lossy(&content)
    );
    assert!(
        report.notes.iter().any(|n| n.contains("TRANSPARENT")),
        "leaving the region unmarked must be disclosed; notes were {:?}",
        report.notes
    );
}

/// The rung that already worked, pinned so the transparency fix above
/// cannot be over-applied into "never fill anything".
#[test]
fn present_ic_still_fills_the_region() {
    let (out, report) = apply_marked("/IC [0 0 1]");
    let doc = Document::from_bytes(out).unwrap();
    let content = all_decoded_content(&doc);
    assert_eq!(report.overlay_transparent, 0);
    assert!(contains(&content, b"0 0 1 rg"), "the /IC colour is used");
    assert!(contains(&content, b" re\n"), "a box is filled");
}

/// A grey or CMYK `/IC` from another producer is painted in the space
/// its length names and disclosed, not read as transparent (G218).
#[test]
fn grey_and_cmyk_ic_fill_the_region_and_say_so() {
    for (ic, op) in [("/IC [0]", &b"0 g"[..]), ("/IC [0 0 0 1]", b"0 0 0 1 k")] {
        let (out, report) = apply_marked(ic);
        let content = all_decoded_content(&Document::from_bytes(out).unwrap());
        assert_eq!(report.overlay_transparent, 0, "{ic}");
        assert_eq!(report.overlay_fill_not_rgb, 1, "{ic}");
        assert!(contains(&content, op), "{ic}: the colour is painted");
        assert!(contains(&content, b" re\n"), "{ic}: a box is filled");
        assert!(
            report.notes.iter().any(|n| n.contains("grey or CMYK /IC")),
            "{ic}: {:?}",
            report.notes
        );
    }
    let (_, report) = apply_marked("/IC [0 0 1]");
    assert_eq!(report.overlay_fill_not_rgb, 0);
}

/// `/RO` takes precedence over everything and pdfcer cannot draw it.
/// The requirement is that this is DISCLOSED and that the region is
/// still visibly marked — an undrawn overlay on a region whose content
/// is already destroyed is the one outcome this feature must not have.
#[test]
fn ro_is_disclosed_and_falls_back_to_a_visible_box() {
    let (out, report) = apply_marked("/RO 7 0 R /IC [0 1 0]");
    let doc = Document::from_bytes(out).unwrap();
    let content = all_decoded_content(&doc);
    assert_eq!(report.overlay_ro_not_drawn, 1);
    assert!(contains(&content, b"0 1 0 rg"), "falls back to the /IC box");
    assert!(
        report.notes.iter().any(|n| n.contains("/RO")),
        "an undrawn /RO must be disclosed; notes were {:?}",
        report.notes
    );
}

/// `/OverlayText` present with no `/DA` is malformed — Table 192 makes
/// `/DA` required whenever `/OverlayText` is. Refusing is not an option
/// (the content is already destroyed by the time the overlay is
/// built), so pdfcer substitutes and says so.
#[test]
fn overlay_text_without_da_substitutes_and_discloses() {
    let (out, report) = apply_marked("/OverlayText (REDACTED)");
    let doc = Document::from_bytes(out).unwrap();
    assert!(contains(&all_decoded_content(&doc), b"REDACTED"));
    assert_eq!(report.overlay_text_burned, 1);
    assert!(
        report.notes.iter().any(|n| n.contains("no /DA")),
        "the substituted /DA must be disclosed; notes were {:?}",
        report.notes
    );
}

/// `/Repeat true` is not implemented. Silence here would be a claim
/// that the region was tiled when it was not.
#[test]
fn repeat_is_ignored_and_disclosed() {
    let (_, report) = apply_marked("/OverlayText (X) /Repeat true /DA (/Helv 8 Tf 0 g)");
    assert!(
        report.notes.iter().any(|n| n.contains("/Repeat")),
        "an ignored /Repeat must be disclosed; notes were {:?}",
        report.notes
    );
}

/// The burnt-in text names a font resource, so that name must resolve
/// from the page AFTER the annotation carrying the `/DA` is deleted.
/// Without the merge the overlay draws with an unresolvable font and a
/// viewer shows nothing — the exact "looks like it worked" failure.
#[test]
fn overlay_font_is_merged_into_the_page_resources() {
    let (out, _) = apply_marked("/OverlayText (HI) /DA (/Helv 9 Tf 0 g)");
    let doc = Document::from_bytes(out).unwrap();
    let pages = page_tree::pages(&doc).unwrap();
    let fonts = pages[0]
        .resources
        .get(b"Font")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict)
        .expect("page must still have a /Font dict");
    assert!(fonts.get(b"Helv").is_some(), "the /DA font must resolve");
    // The page's pre-existing font is untouched.
    assert!(fonts.get(b"F1").is_some(), "existing resources survive");
}

/// THE SECOND REPORTED DEFECT: the find-and-mark path built its
/// `RedactSpec` internally with `fill: None, overlay_text: None`, so
/// every appearance choice an operator made was discarded before it
/// reached a file — silently, because a mark with no `/IC` is a
/// perfectly valid mark.
///
/// Asserted END TO END (search → mark → save → reload → apply → the
/// bytes) rather than by inspecting the authored annotation, because
/// the annotation is DELETED by apply. A test that stopped at the mark
/// would prove the appearance was written to an object that does not
/// survive, which is exactly the gap that let this ship.
#[test]
fn marks_from_search_carry_the_operators_chosen_appearance() {
    use pdfcer_forms::annot_author::{Color, RedactAppearance};

    let doc = Document::from_bytes(redactable_pdf()).unwrap();
    let mut session = EditSession::new(doc);
    let appearance = RedactAppearance {
        fill: Some(Color::Rgb(0.0, 0.5, 1.0)),
        overlay_text: Some("GONE".to_string()),
        quadding: Quadding::Center,
    };
    let ids = session
        .redaction_mut()
        .mark_redactions_by_search_styled(
            "SECRET",
            &pdfcer_text_edit::search::TextSearchOptions::default(),
            &appearance,
        )
        .unwrap();
    assert!(!ids.is_empty(), "search should have found SECRET");
    let (marked, _) = session
        .to_incremental_bytes(&SaveOptions::identity())
        .unwrap();

    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    let content = all_decoded_content(&Document::from_bytes(out).unwrap());
    assert_eq!(report.overlay_text_burned, 1, "the caption must be drawn");
    assert_eq!(report.overlay_transparent, 0, "a fill WAS chosen");
    assert!(contains(&content, b"GONE"), "the operator's caption");
    assert!(
        contains(&content, b"0 0.5 1 rg"),
        "the operator's fill colour; content was {:?}",
        String::from_utf8_lossy(&content)
    );
}

/// The unstyled verb keeps its historical meaning, so adding the
/// styled sibling cannot have quietly changed every existing caller.
#[test]
fn unstyled_search_marks_still_default_to_no_appearance() {
    let doc = Document::from_bytes(mark_and_save(&redactable_pdf())).unwrap();
    let (_, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.overlay_text_burned, 0);
    assert_eq!(report.overlay_transparent, 1);
}

/// `/OverlayText` is a PDF text string (§7.9.2.2), so a UTF-16BE one
/// must decode rather than being burnt in as mojibake — permanently,
/// on the one operation with no undo.
#[test]
fn utf16be_overlay_text_decodes_before_layout() {
    // FEFF "NO" in UTF-16BE, as a hex string.
    let (out, report) = apply_marked("/OverlayText <FEFF004E004F> /DA (/Helv 9 Tf 0 g)");
    let doc = Document::from_bytes(out).unwrap();
    let content = all_decoded_content(&doc);
    assert_eq!(report.overlay_text_burned, 1);
    assert!(contains(&content, b"NO"), "UTF-16BE must be decoded");
    assert!(
        !contains(&content, b"\x00N"),
        "the raw UTF-16 code units must not reach the page"
    );
}
