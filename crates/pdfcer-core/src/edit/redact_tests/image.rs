//! Images under a region: cells destroyed, placements removed, refusals.

use super::*;

#[test]
fn a_partially_covered_image_has_its_covered_cells_destroyed() {
    // Placement (50,100)-(150,150); region (60,110)-(120,140) covers
    // u 0.1..0.7 → cols 0..3 and v 0.2..0.8 → rows 0..4 of a 4×4 grid.
    let pdf = image_pdf(b"q 100 0 0 50 50 100 cm /Im1 Do Q", gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();

    assert_eq!(report.images_cleared, 1);
    assert_eq!(report.images_removed, 0);
    assert_eq!(report.images_cloned_shared, 0);
    assert_eq!(report.marks_retained, 0);
    assert_eq!(carrier_action(&report, "images"), CarrierAction::Scrubbed);
    assert!(!report.has_disclosed_residuals());

    let (out_doc, xobjects, content) = output_page(&out);
    // The Do now names the clone; the old name is no longer painted.
    assert!(
        !contains(&content, b"/Im1 Do"),
        "{}",
        String::from_utf8_lossy(&content)
    );
    assert!(contains(&content, b"/pdfceRd5_1 Do"));
    let clone_id = xobjects
        .get(b"pdfceRd5_1")
        .and_then(Object::as_reference)
        .unwrap();
    let (samples, w, h, dict) = decode_object(&out_doc, clone_id);
    assert_eq!((w, h), (4, 4));
    assert_eq!(
        dict.get(b"Filter")
            .and_then(Object::as_name)
            .map(|n| n.as_bytes()),
        Some(&b"FlateDecode"[..])
    );
    for row in 0..4 {
        assert_eq!(
            &samples[row * 4..row * 4 + 4],
            &[0xFF, 0xFF, 0xFF, 0x20],
            "row {row}"
        );
    }
    // The original (its only use was this placement) is a 1×1 blank.
    let (orig, w, h, _) = decode_object(&out_doc, ObjId::new(5, 0));
    assert_eq!((w, h), (1, 1));
    assert_eq!(orig, vec![0xFF]);
    // And no byte of the original's 0xFF grid survives in the file: the
    // absence proof, over the OUTPUT bytes.
    assert!(!contains(&out, &[0x20; 16]));
}

#[test]
fn a_wholly_covered_image_is_removed_from_the_page_outright() {
    let pdf = image_pdf(b"q 100 0 0 50 50 100 cm /Im1 Do Q", gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[0.0, 0.0, 300.0, 200.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();

    assert_eq!(report.images_removed, 1);
    assert_eq!(report.images_cleared, 0);
    assert!(
        report.notes.iter().any(|n| n.contains("REMOVED ENTIRELY")),
        "{:?}",
        report.notes
    );

    let (out_doc, _xobjects, content) = output_page(&out);
    assert!(
        !contains(&content, b"Do"),
        "{}",
        String::from_utf8_lossy(&content)
    );
    let (orig, w, h, _) = decode_object(&out_doc, ObjId::new(5, 0));
    assert_eq!((w, h), (1, 1));
    assert_eq!(orig, vec![0xFF]);
    assert!(!contains(&out, &[0x20; 16]));
}

#[test]
fn a_shared_image_is_cloned_and_the_original_survives_for_its_other_placement() {
    // Two placements of /Im1; only the first is marked.
    let content = b"q 100 0 0 50 50 100 cm /Im1 Do Q q 100 0 0 50 150 20 cm /Im1 Do Q";
    let pdf = image_pdf(content, gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();

    assert_eq!(report.images_cleared, 1);
    assert_eq!(report.images_cloned_shared, 1);
    assert!(
        report.notes.iter().any(|n| n.contains("SHARED")),
        "{:?}",
        report.notes
    );

    let (out_doc, _x, content) = output_page(&out);
    assert!(contains(&content, b"/pdfceRd5_1 Do"));
    assert!(
        contains(&content, b"/Im1 Do"),
        "the unmarked placement keeps the original"
    );
    let (orig, w, _h, _) = decode_object(&out_doc, ObjId::new(5, 0));
    assert_eq!(w, 4);
    assert_eq!(orig, vec![0x20; 16], "the original is untouched");
}

#[test]
fn an_undestroyable_image_retains_its_mark_and_the_other_marks_apply() {
    let content = b"q 100 0 0 50 50 100 cm /Im1 Do Q BT /F1 24 Tf 20 20 Td (SECRET PUBLIC) Tj ET";
    let pdf = image_pdf(content, undecodable_image(), vec![]);
    // One mark over the image, one over "SECRET" (by search).
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let marked = mark_and_save(&marked);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();

    assert_eq!(report.marks_retained, 1);
    assert_eq!(report.marks_applied, 1);
    assert!(report.glyphs_removed >= 6, "{report:?}");
    assert_eq!(
        carrier_action(&report, "images"),
        CarrierAction::DisclosedNotScrubbed
    );
    assert!(report.has_disclosed_residuals());
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("RETAINED") && n.contains("JBIG2")),
        "{:?}",
        report.notes
    );

    let out_doc = Document::from_bytes(out.clone()).unwrap();
    // The retained mark is still IN the output as an unapplied /Redact.
    assert_eq!(count_redaction_marks(&out_doc.view()), 1);
    // The image is still painted (nothing was masked over it).
    let (_d, _x, content) = output_page(&out);
    assert!(contains(&content, b"/Im1 Do"));
    assert!(!contains(&all_decoded_content(&out_doc), b"SECRET"));
}

#[test]
fn every_mark_undestroyable_is_refused_by_name() {
    let pdf = image_pdf(
        b"q 100 0 0 50 50 100 cm /Im1 Do Q",
        undecodable_image(),
        vec![],
    );
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let err = apply_redactions(&doc, &SaveOptions::identity()).unwrap_err();
    assert!(
        matches!(&err, RedactError::ImageUndestroyable { page: 1, reason } if reason.contains("decoded")),
        "expected a named refusal, got {err:?}"
    );
}

#[test]
fn a_touch_of_the_bounding_box_destroys_nothing() {
    // Region abuts the placement's right edge at x = 150 exactly.
    let pdf = image_pdf(b"q 100 0 0 50 50 100 cm /Im1 Do Q", gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[150.0, 100.0, 200.0, 150.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.images_cleared, 0);
    assert_eq!(report.images_removed, 0);
    let (out_doc, _x, content) = output_page(&out);
    assert!(contains(&content, b"/Im1 Do"));
    let (orig, _, _, _) = decode_object(&out_doc, ObjId::new(5, 0));
    assert_eq!(orig, vec![0x20; 16]);
}

#[test]
fn an_inline_image_is_re_encoded_with_its_covered_cells_destroyed() {
    // 2×2 gray inline image, all 0xFF, placed (50,100)-(150,150).
    let mut content = b"q 100 0 0 50 50 100 cm BI /W 2 /H 2 /CS /G /BPC 8 ID ".to_vec();
    content.extend_from_slice(&[0x20; 4]);
    content.extend_from_slice(b" EI Q");
    let pdf = image_pdf(&content, gray_4x4(), vec![]);
    // Left half of the placement → column 0 of both rows.
    let marked = mark_rects(pdf, &[[50.0, 100.0, 100.0, 150.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.images_cleared, 1);

    let (out_doc, _x, content) = output_page(&out);
    let cs = ContentStream::parse(content).unwrap();
    let inline = cs
        .operations()
        .find_map(|op| match &op.operator.kind {
            ContentTokenKind::InlineImage { params, data } => Some((params.clone(), *data)),
            _ => None,
        })
        .expect("the inline image survives, re-encoded");
    let raw = inline.1.slice(&cs.buf).unwrap();
    assert_eq!(
        inline
            .0
            .get(b"Filter")
            .and_then(Object::as_name)
            .map(|n| n.as_bytes()),
        Some(&b"FlateDecode"[..])
    );
    let coded =
        crate::image_codec::decode_image_view(&out_doc.view(), &inline.0, raw, true).unwrap();
    assert_eq!(coded.samples, vec![0xFF, 0x20, 0xFF, 0x20]);
}

#[test]
fn a_wholly_covered_inline_image_is_removed() {
    let mut content = b"q 100 0 0 50 50 100 cm BI /W 2 /H 2 /CS /G /BPC 8 ID ".to_vec();
    content.extend_from_slice(&[0xFF; 4]);
    content.extend_from_slice(b" EI Q");
    let pdf = image_pdf(&content, gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[0.0, 0.0, 300.0, 200.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.images_removed, 1);
    let (_d, _x, content) = output_page(&out);
    assert!(
        !contains(&content, b"BI"),
        "{}",
        String::from_utf8_lossy(&content)
    );
    assert!(!contains(&content, b"EI"));
}

#[test]
fn a_jpeg_is_decoded_cleared_and_re_encoded_losslessly() {
    // pdfcer-image-codec's GRAY_2X2 fixture: 2x2 gray, pixels 0,85,170,255.
    let jpeg: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02, 0x03, 0x02,
        0x02, 0x03, 0x03, 0x03, 0x03, 0x04, 0x03, 0x03, 0x04, 0x05, 0x08, 0x05, 0x05, 0x04, 0x04,
        0x05, 0x0A, 0x07, 0x07, 0x06, 0x08, 0x0C, 0x0A, 0x0C, 0x0C, 0x0B, 0x0A, 0x0B, 0x0B, 0x0D,
        0x0E, 0x12, 0x10, 0x0D, 0x0E, 0x11, 0x0E, 0x0B, 0x0B, 0x10, 0x16, 0x10, 0x11, 0x13, 0x14,
        0x15, 0x15, 0x15, 0x0C, 0x0F, 0x17, 0x18, 0x16, 0x14, 0x18, 0x12, 0x14, 0x15, 0x14, 0xFF,
        0xC0, 0x00, 0x0B, 0x08, 0x00, 0x02, 0x00, 0x02, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xC4, 0x00,
        0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x08, 0xFF, 0xC4, 0x00, 0x1E, 0x10, 0x00, 0x00, 0x04, 0x07, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x06, 0x07, 0x02,
        0x16, 0x27, 0x35, 0x45, 0x53, 0x62, 0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F,
        0x00, 0x7F, 0x21, 0x18, 0x96, 0xD6, 0x47, 0x4F, 0x53, 0xC4, 0xA5, 0xB8, 0xBE, 0x10, 0xB6,
        0xA8, 0x78, 0x1F, 0xFF, 0xD9,
    ];
    let image = stream_body(
        "/Type /XObject /Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 \
         /ColorSpace /DeviceGray /Filter /DCTDecode",
        jpeg,
    );
    // What the codec yields for the untouched right column.
    let probe = Document::from_bytes(image_pdf(b"", image.clone(), vec![])).unwrap();
    let (before, _, _, _) = decode_object(&probe, ObjId::new(5, 0));

    let pdf = image_pdf(b"q 100 0 0 50 50 100 cm /Im1 Do Q", image, vec![]);
    let marked = mark_rects(pdf, &[[50.0, 100.0, 100.0, 150.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.images_cleared, 1);

    let (out_doc, xobjects, _c) = output_page(&out);
    let clone_id = xobjects
        .get(b"pdfceRd5_1")
        .and_then(Object::as_reference)
        .unwrap();
    let (samples, w, h, dict) = decode_object(&out_doc, clone_id);
    assert_eq!((w, h), (2, 2));
    assert_eq!(
        dict.get(b"Filter")
            .and_then(Object::as_name)
            .map(|n| n.as_bytes()),
        Some(&b"FlateDecode"[..])
    );
    assert_eq!(samples, vec![0xFF, before[1], 0xFF, before[3]]);
    // The JPEG codestream itself is gone from the file.
    assert!(!contains(&out, jpeg));
}

#[test]
fn a_soft_mask_is_destroyed_with_its_image() {
    // /Im1 (object 5) carries /SMask 7 0 R, a 4×4 gray alpha of 0x80.
    let image = stream_body(
        "/Type /XObject /Subtype /Image /Width 4 /Height 4 /BitsPerComponent 8 \
         /ColorSpace /DeviceGray /SMask 7 0 R",
        &[0x20; 16],
    );
    let smask = stream_body(
        "/Type /XObject /Subtype /Image /Width 4 /Height 4 /BitsPerComponent 8 \
         /ColorSpace /DeviceGray",
        &[0x80; 16],
    );
    let pdf = image_pdf(b"q 100 0 0 50 50 100 cm /Im1 Do Q", image, vec![smask]);
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, _report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();

    let (out_doc, xobjects, _c) = output_page(&out);
    let clone_id = xobjects
        .get(b"pdfceRd5_1")
        .and_then(Object::as_reference)
        .unwrap();
    let (_s, _w, _h, dict) = decode_object(&out_doc, clone_id);
    let sm_id = dict.get(b"SMask").and_then(Object::as_reference).unwrap();
    assert_ne!(sm_id, ObjId::new(7, 0), "the clone has its own mask");
    let (alpha, w, h, _) = decode_object(&out_doc, sm_id);
    assert_eq!((w, h), (4, 4));
    for row in 0..4 {
        assert_eq!(
            &alpha[row * 4..row * 4 + 4],
            &[0x00, 0x00, 0x00, 0x80],
            "row {row}"
        );
    }
    // The original mask is tombstoned with the original image.
    let (om, w, h, _) = decode_object(&out_doc, ObjId::new(7, 0));
    assert_eq!((w, h), (1, 1));
    assert_eq!(om, vec![0]);
    assert!(!contains(&out, &[0x80; 16]));
}
