//! A clip made while a soft mask is in force outlives `/SMask /None`
//! (ISO 32000-1 Table 58: the reset replaces the soft mask; the clipping
//! path is a separate parameter, §8.5.4, and only `Q` widens it).

use super::type1_names_beat_builtin_codes::{build, ink, render, stream};

/// A 100 × 100 page under a luminosity mask that passes everything, then
/// `content`.
fn page(content: &str) -> Vec<u8> {
    let content = format!("/Masked gs {content}\n");
    build(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
        ),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /ExtGState << \
              /Masked << /SMask << /Type /Mask /S /Luminosity /G 5 0 R >> >> \
              /Plain << /SMask /None >> >> >> >>"
                .to_vec(),
        ),
        (4, stream("", content.as_bytes())),
        (
            5,
            stream(
                "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
                 /Group << /S /Transparency /CS /DeviceGray >>",
                b"1 g 0 0 100 100 re f",
            ),
        ),
    ])
}

#[test]
fn a_clip_made_under_the_mask_still_clips_after_the_reset() {
    let r = render(page(
        "q 20 20 60 60 re W n /Plain gs 0 g 0 0 100 100 re f Q",
    ));
    assert!(ink(&r, 20..80) > 3000, "the clipped square is painted");
    assert_eq!(ink(&r, 0..20) + ink(&r, 80..100), 0, "nothing outside it");
}

#[test]
fn two_clips_under_the_mask_both_survive_the_reset() {
    let r = render(page(
        "20 0 60 100 re W n 0 20 100 60 re W n /Plain gs 0 g 0 0 100 100 re f",
    ));
    assert_eq!(ink(&r, 20..80), 3600);
    assert_eq!(ink(&r, 0..20) + ink(&r, 80..100), 0);
}

#[test]
fn the_reset_without_a_clip_still_uncovers_the_whole_page() {
    let r = render(page("/Plain gs 0 g 0 0 100 100 re f"));
    assert_eq!(ink(&r, 0..100), 10_000);
}

#[test]
fn an_empty_clip_made_under_the_mask_still_admits_nothing_after_the_reset() {
    // A lone `m` is an empty path, and clipping to it leaves no region
    // (§8.5.4).
    let r = render(page("q 50 50 m W n /Plain gs 0 g 0 0 100 100 re f Q"));
    assert_eq!(ink(&r, 0..100), 0);
}
