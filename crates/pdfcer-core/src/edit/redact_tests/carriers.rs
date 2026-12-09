//! Carriers beyond the page: Info strings, structure tree, object streams.

use super::*;

#[test]
fn info_dictionary_strings_are_scrubbed_and_disclosed() {
    let content = b"BT /F1 24 Tf 20 100 Td (SECRET PUBLIC) Tj ET";
    let stream = format!(
        "<< /Length {} >>\nstream\n{}\nendstream",
        content.len(),
        std::str::from_utf8(content).unwrap()
    );
    let pdf = assemble(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            &stream,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            "<< /Title (SECRET dossier) /Author (Nobody) >>",
        ],
        "/Info 6 0 R",
    );
    let marked = mark_and_save(&pdf);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert!(!contains(&out, b"SECRET"), "SECRET survived in /Info");
    assert!(report.info_strings_scrubbed >= 1);
    // The non-matching /Author entry survives.
    assert!(contains(&out, b"Nobody"));
    // The carrier is reported as scrubbed.
    assert!(
        report
            .carriers
            .iter()
            .any(|c| c.carrier == "info" && c.action == CarrierAction::Scrubbed)
    );
}

/// A METADATA STRING SHORTER THAN THE REDACTED RUN. The old rule could
/// not see this, and reported `scrubbed` anyway (`Pass 282.0`).
///
/// The page run is `PROJECT ORION BUDGET`; `/Keywords` is just `ORION`.
/// The pre-282 test was *"does the entry contain a redacted run?"* — and
/// `ORION` does not contain `PROJECT ORION BUDGET`, so the entry survived
/// while the carrier line said the carrier was clean.
///
/// Direction is the whole bug: containment only ever finds metadata that
/// quotes the run **whole or longer**, and metadata is almost always
/// shorter than the sentence it summarises.
#[test]
fn an_info_entry_shorter_than_the_redacted_run_is_scrubbed() {
    let content = b"BT /F1 24 Tf 20 100 Td (PROJECT ORION BUDGET) Tj ET";
    let stream = format!(
        "<< /Length {} >>\nstream\n{}\nendstream",
        content.len(),
        std::str::from_utf8(content).unwrap()
    );
    let pdf = assemble(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            &stream,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            "<< /Keywords (ORION) /Author (Nobody) >>",
        ],
        "/Info 6 0 R",
    );
    // MARKED BY RECTANGLE, NOT BY SEARCH, AND THAT IS THE WHOLE TEST.
    //
    // The first version searched for "ORION", so the removed run WAS
    // "ORION" — which `/Keywords (ORION)` contains, so the old containment
    // rule matched and a sabotage of the token split stayed GREEN. A
    // fixture that cannot exhibit the defect its test names is this
    // project's most-recorded way to ship one.
    //
    // A rectangle over the whole line removes "PROJECT ORION BUDGET", which
    // `/Keywords (ORION)` does NOT contain. Only the token rule can see it.
    let marked = mark_rects(pdf, &[[10.0, 90.0, 390.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert!(
        report
            .redacted_text
            .iter()
            .any(|t| t.contains("PROJECT") && t.contains("BUDGET")),
        "the fixture must remove a run LONGER than the metadata string, or it measures containment rather than tokens: {:?}",
        report.redacted_text
    );
    assert!(
        !contains(&out, b"ORION"),
        "the /Keywords entry shares a word with the redacted run and must go"
    );
    assert!(report.info_strings_scrubbed >= 1, "{report:?}");
    // The unrelated entry still survives — the scrub is over-eager by
    // design, not indiscriminate.
    assert!(contains(&out, b"Nobody"));
}

/// A ONE-CHARACTER REDACTION SCRUBS NOTHING, AND SAYS SO.
///
/// With no floor, *"does `/Keywords` contain `X`?"* is true of almost every
/// document, and the scrub empties the dictionary on a coincidence. That is
/// not hypothetical: a producer that draws one glyph per show operator
/// makes **every** redacted piece one character long, and the consuming
/// project's independent absence proof hit the same wall — *"not finding
/// leaked text; it is finding the alphabet"*.
///
/// The honest outcome is `DISCLOSED_NOT_SCRUBBED`: the dictionary is
/// present, it was not scrubbed, and the operator is the one who has to
/// look. Reporting `scrubbed` (or, as the code did before, `absent`) claims
/// a clean carrier nobody checked.
#[test]
fn a_redaction_too_short_to_be_evidence_discloses_instead_of_guessing() {
    let content = b"BT /F1 24 Tf 20 100 Td (X) Tj ET";
    let stream = format!(
        "<< /Length {} >>\nstream\n{}\nendstream",
        content.len(),
        std::str::from_utf8(content).unwrap()
    );
    let pdf = assemble(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            &stream,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            "<< /Title (Annual Report) /Author (Nobody) >>",
        ],
        "/Info 6 0 R",
    );
    let marked = mark_and_save_text(&pdf, "X");
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();

    assert_eq!(
        report.info_strings_scrubbed, 0,
        "one character is not evidence: {report:?}"
    );
    assert!(
        contains(&out, b"Annual Report"),
        "the title shares no word with the redacted text and must survive"
    );
    assert!(
        report.carriers.iter().any(|c| c.carrier == "info"
            && c.present
            && c.action == CarrierAction::DisclosedNotScrubbed),
        "an unverifiable carrier is disclosed, never reported clean: {:?}",
        report.carriers
    );
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("/Info present and NOT scrubbed")),
        "the operator is told what to review by hand: {:?}",
        report.notes
    );
}

/// A present, checked, genuinely clean `/Info` is `checked_clean` — not
/// `absent`, which is what this branch reported before `Pass 282.0`.
///
/// Three different facts, and the old code collapsed two of them: *there
/// is no such dictionary*, *there is one and it carries nothing redacted*,
/// and *there is one and pdfcer removed something from it*. A shell that
/// tells an operator "nothing to do" when the truth is "checked, clean"
/// has erased the difference between a diligence sweep and a no-op.
#[test]
fn a_clean_info_is_reported_checked_not_absent() {
    let content = b"BT /F1 24 Tf 20 100 Td (PROJECT ORION BUDGET) Tj ET";
    let stream = format!(
        "<< /Length {} >>\nstream\n{}\nendstream",
        content.len(),
        std::str::from_utf8(content).unwrap()
    );
    let pdf = assemble(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            &stream,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            "<< /Author (Nobody) /Creator (Something Else Entirely) >>",
        ],
        "/Info 6 0 R",
    );
    let marked = mark_and_save_text(&pdf, "ORION");
    let doc = Document::from_bytes(marked).unwrap();
    let (_out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.info_strings_scrubbed, 0);
    assert!(
        report
            .carriers
            .iter()
            .any(|c| c.carrier == "info" && c.present && c.action == CarrierAction::CheckedClean),
        "present and clean is its own answer: {:?}",
        report.carriers
    );
}

#[test]
fn a_structure_tree_with_nothing_over_redacted_content_is_checked_clean() {
    // The tree is walked (`redact_struct`); an element enclosing no
    // redacted content keeps its text and is not a residual.
    let content = b"BT /F1 24 Tf 20 100 Td (SECRET PUBLIC) Tj ET";
    let stream = format!(
        "<< /Length {} >>\nstream\n{}\nendstream",
        content.len(),
        std::str::from_utf8(content).unwrap()
    );
    let pdf = assemble(
        &[
            "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 6 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            &stream,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            "<< /Type /StructTreeRoot /K [] >>",
        ],
        "",
    );
    let marked = mark_and_save(&pdf);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    // The visible content is still removed...
    assert!(!contains(&out, b"SECRET"));
    assert!(!report.has_disclosed_residuals(), "{report:?}");
    assert!(report.carriers.iter().any(|c| {
        c.carrier == "struct_tree" && c.present && c.action == CarrierAction::CheckedClean
    }));
}

#[test]
fn nothing_to_apply_is_a_named_error() {
    let doc = Document::from_bytes(redactable_pdf()).unwrap();
    let err = apply_redactions(&doc, &SaveOptions::identity()).unwrap_err();
    assert!(matches!(err, RedactError::NothingToApply));
}

#[test]
fn redacting_content_with_an_objstm_info_decomposes_the_container() {
    // Sanity: the fixture loads and /Info came from the object stream.
    let pdf = build_objstm_pdf();
    let d0 = Document::from_bytes(pdf.clone()).unwrap();
    let info_id = d0
        .trailer()
        .get(b"Info")
        .and_then(Object::as_reference)
        .unwrap();
    assert_eq!(
        d0.get(info_id).unwrap().provenance.container(),
        Some(ObjId::new(6, 0)),
        "the /Info dict must start life compressed in object stream 6"
    );

    let marked = mark_and_save(&pdf);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();

    // If the container were re-emitted verbatim, the compressed /Info's
    // "SECRET dossier" would survive. It must not.
    assert!(
        !contains(&out, b"SECRET"),
        "SECRET survived — the object stream was not decomposed"
    );
    let back = Document::from_bytes(out.clone()).unwrap();
    assert!(!contains(&all_decoded_content(&back), b"SECRET"));
    assert!(
        report.containers_decomposed >= 1,
        "the /Info's object stream must be decomposed"
    );
    assert!(report.info_strings_scrubbed >= 1);
    // The unrelated /Author survives the scrub + decomposition.
    assert!(contains(&out, b"Nobody"));
}
