//! Vector paths and shadings under a region: cut, deleted or disclosed.

use super::*;

#[test]
fn a_vector_path_crossing_a_region_is_cut_and_one_inside_is_deleted() {
    // A line through the region, a filled square wholly inside it, a
    // rectangle far away, and a clip-only path (`W n`) inside it that
    // must be left alone.
    let content = b"0 100 m 300 150 l S 70 120 10 10 re f 200 10 20 20 re f 65 115 20 20 re W n";
    let pdf = image_pdf(content, gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.vector_paths_cut, 2, "{report:?}");
    assert_eq!(report.vector_paths_dropped, 1);
    assert_eq!(report.vector_paths_intersecting, 0);
    assert_eq!(
        carrier_action(&report, "vector_paths"),
        CarrierAction::Scrubbed
    );
    assert!(!report.has_disclosed_residuals());
    assert!(
        report.notes.iter().any(|n| n.contains("were CUT")),
        "{:?}",
        report.notes
    );

    let (_d, _x, content) = output_page(&out);
    let text = String::from_utf8_lossy(&content);
    assert!(
        !text.contains("70 120 10 10 re"),
        "the inside square is gone: {text}"
    );
    assert!(
        text.contains("200 10 20 20 re"),
        "the far rectangle is untouched: {text}"
    );
    assert!(
        text.contains("65 115 20 20 re W n"),
        "the clip is untouched: {text}"
    );
    assert!(
        !text.contains("0 100 m 300 150 l S"),
        "the line was rewritten: {text}"
    );
    // Two stroke pieces: the line enters the (expanded) region and leaves it.
    assert_eq!(text.matches(" l\n").count(), 2, "{text}");
}

#[test]
fn an_axial_shading_whose_clip_meets_the_region_is_cut_and_one_clipped_away_is_not() {
    let content = b"q 50 100 100 50 re W n /Sh1 sh Q q 200 10 20 20 re W n /Sh1 sh Q";
    let shading = b"<< /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 300 0] \
                    /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> >>"
        .to_vec();
    let marked = mark_rects(
        shading_page(content, shading),
        &[[60.0, 110.0, 120.0, 140.0]],
    );
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.shadings_cut, 1, "{report:?}");
    assert_eq!(report.shadings_intersecting, 0, "{report:?}");
    assert_eq!(carrier_action(&report, "shadings"), CarrierAction::Scrubbed);
    assert!(!report.has_disclosed_residuals(), "{:?}", report.carriers);
    let (_d, _x, out_content) = output_page(&out);
    let text = String::from_utf8_lossy(&out_content);
    // The crossing `sh` is wrapped in a region-excluding clip; the far
    // one is left as authored.
    assert!(
        text.contains("60 110 m\n120 110 l\n120 140 l\n60 140 l\nh\nW* n\n/Sh1 sh\nQ"),
        "{text}"
    );
    assert!(text.contains("q 200 10 20 20 re W n /Sh1 sh Q"), "{text}");
}

#[test]
fn a_mesh_shading_under_the_region_is_disclosed_not_cut() {
    // A type 4 (free-form Gouraud) mesh: its vertex data would survive a
    // clip, so it is a residual.
    let content = b"/Sh1 sh";
    let shading = stream_body(
        "/ShadingType 4 /ColorSpace /DeviceGray /BitsPerCoordinate 8 \
         /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 300 0 200 0 1]",
        &[0, 0, 0, 0, 0, 255, 0, 128, 0, 0, 255, 255],
    );
    let marked = mark_rects(
        shading_page(content, shading),
        &[[60.0, 110.0, 120.0, 140.0]],
    );
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.shadings_cut, 0, "{report:?}");
    assert_eq!(report.shadings_intersecting, 1, "{report:?}");
    assert_eq!(
        carrier_action(&report, "shadings"),
        CarrierAction::DisclosedNotScrubbed
    );
    assert!(report.has_disclosed_residuals());
    let (_d, _x, out_content) = output_page(&out);
    assert!(contains(&out_content, content));
}

#[test]
fn a_vector_path_outside_every_region_is_left_byte_identical() {
    let content = b"200 10 m 250 30 l S";
    let pdf = image_pdf(content, gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.vector_paths_cut, 0);
    assert_eq!(report.vector_paths_intersecting, 0);
    assert_eq!(
        carrier_action(&report, "vector_paths"),
        CarrierAction::Absent
    );
    let (_d, _x, out_content) = output_page(&out);
    assert!(contains(&out_content, content));
}

#[test]
fn a_malformed_path_object_is_a_disclosed_residual_not_a_cut() {
    // A `cm` between construction and paint: §8.2 forbids it, and the
    // bytes cannot be replaced as a unit.
    let content = b"0 100 m 300 150 l 1 0 0 1 0 0 cm S";
    let pdf = image_pdf(content, gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (_out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.vector_paths_cut, 0);
    assert_eq!(report.vector_paths_intersecting, 1);
    assert_eq!(
        carrier_action(&report, "vector_paths"),
        CarrierAction::DisclosedNotScrubbed
    );
    assert!(report.has_disclosed_residuals());
}

#[test]
fn a_clip_marked_painted_path_keeps_its_clip_and_cuts_its_paint() {
    // `re W f`: the fill is cut, the clip survives as the ORIGINAL rect.
    let content = b"50 100 100 50 re W f 0 0 m 10 10 l S";
    let pdf = image_pdf(content, gray_4x4(), vec![]);
    let marked = mark_rects(pdf, &[[60.0, 110.0, 120.0, 140.0]]);
    let doc = Document::from_bytes(marked).unwrap();
    let (out, report) = apply_redactions(&doc, &SaveOptions::identity()).unwrap();
    assert_eq!(report.vector_paths_cut, 1);
    assert_eq!(report.vector_clips_kept, 1);
    let (_d, _x, content) = output_page(&out);
    let text = String::from_utf8_lossy(&content);
    assert!(text.contains("50 100 100 50 re W n"), "{text}");
    // The paint comes first, as four strips, then the clip.
    let paint_at = text.find(" f\n").or_else(|| text.find("\nf\n")).unwrap();
    let clip_at = text.find("re W n").unwrap();
    assert!(paint_at < clip_at, "{text}");
    assert!(
        text.contains("0 0 m 10 10 l S"),
        "the later stroke is untouched: {text}"
    );
}
