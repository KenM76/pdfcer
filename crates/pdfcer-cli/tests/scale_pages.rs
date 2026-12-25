//! # `pdfcer scale-pages` integration tests (`Pass 364.0`)
//!
//! Through the binary, because the per-page disclosure (scale, offset,
//! mode) and the flag wiring are what unit tests on core cannot see.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

fn build_pdf(bodies: &[String]) -> Vec<u8> {
    let mut buf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// A1 landscape with a Square annotation — the downscale case.
fn a1_sheet() -> Vec<u8> {
    let content = "0 0 m 2384 1684 l S";
    build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 2384 1684] /Resources << >> \
         /Contents 4 0 R /Annots [5 0 R] >>"
            .into(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Annot /Subtype /Square /Rect [100 100 300 300] >>".into(),
    ])
}

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("pdfcer-scale-pages-{}-{name}", std::process::id()))
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

#[test]
fn scale_pages_downscales_and_discloses_each_page() {
    let input = tmp("in.pdf");
    let output = tmp("out.pdf");
    std::fs::write(&input, a1_sheet()).unwrap();
    let out = run(&[
        "scale-pages",
        input.to_str().unwrap(),
        "-o",
        output.to_str().unwrap(),
        "--size",
        "letter",
        "--verify-undo",
    ]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");

    // Letter, turned to the landscape sheet (the default `match`).
    assert!(stderr.contains("page 1: scale=0.332215"), "{stderr}");
    assert!(
        stderr.contains("mode=fit sheet=792.0000x612.0000"),
        "{stderr}"
    );
    assert!(
        stderr.contains("target turned to match the page"),
        "{stderr}"
    );
    assert!(stdout.contains("pages_scaled=1"), "{stdout}");
    assert!(stdout.contains("annotations=1"), "{stdout}");
    assert!(stdout.contains("undo_identical=1"), "{stdout}");

    // The saved file IS the new sheet: scaling it to the same size again
    // is the identity.
    let again = tmp("again.pdf");
    let out = run(&[
        "scale-pages",
        output.to_str().unwrap(),
        "-o",
        again.to_str().unwrap(),
        "--size",
        "792x612",
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("page 1: scale=1.000000 offset=(0.0000, 0.0000)"),
        "{stderr}"
    );
    let _ = std::fs::remove_file(&again);

    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&output);
}

#[test]
fn scale_pages_takes_a_custom_size_and_exact_orientation() {
    let input = tmp("in2.pdf");
    let output = tmp("out2.pdf");
    std::fs::write(&input, a1_sheet()).unwrap();
    let out = run(&[
        "scale-pages",
        input.to_str().unwrap(),
        "-o",
        output.to_str().unwrap(),
        "--size",
        "400x800",
        "--orientation",
        "exact",
        "--scale-mode",
        "fill",
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(
        stderr.contains("mode=fill sheet=400.0000x800.0000"),
        "{stderr}"
    );
    assert!(!stderr.contains("turned"), "{stderr}");
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&output);
}

#[test]
fn scale_pages_refuses_an_unknown_size() {
    let input = tmp("in3.pdf");
    std::fs::write(&input, a1_sheet()).unwrap();
    let out = run(&[
        "scale-pages",
        input.to_str().unwrap(),
        "-o",
        tmp("out3.pdf").to_str().unwrap(),
        "--size",
        "b99",
    ]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("neither a sheet name"), "{stderr}");
    assert!(!tmp("out3.pdf").exists());
    let _ = std::fs::remove_file(&input);
}

/// A letter page filled through two patterns: a shading pattern with a
/// readable `/Matrix` and one whose `/Matrix` is five numbers.
fn patterned_page() -> Vec<u8> {
    let content = "/Pattern cs /P0 scn 0 0 612 792 re f";
    let shading = "/Shading << /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 1 0] \
                   /Function << /FunctionType 2 /Domain [0 1] /N 1 >> >>";
    build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
         /Resources << /Pattern << /P0 5 0 R /Bad 6 0 R >> >> /Contents 4 0 R >>"
            .into(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        format!("<< /PatternType 2 /Matrix [2 0 0 2 100 100] {shading} >>"),
        format!("<< /PatternType 2 /Matrix [1 0 0 1 0] {shading} >>"),
    ])
}

#[test]
fn scale_pages_reports_placed_and_unreadable_patterns() {
    let input = tmp("in-pat.pdf");
    let output = tmp("out-pat.pdf");
    std::fs::write(&input, patterned_page()).unwrap();
    let out = run(&[
        "scale-pages",
        input.to_str().unwrap(),
        "-o",
        output.to_str().unwrap(),
        "--size",
        "a4",
        "--verify-undo",
    ]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert!(
        stdout.contains("patterns=1 patterns_unchanged=1"),
        "{stdout}"
    );
    assert!(stdout.contains("undo_identical=1"), "{stdout}");
    assert!(
        stderr.contains("1 pattern(s) left as they were"),
        "{stderr}"
    );
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&output);
}

/// A letter page whose `/Redact` mark has a seven-number `/QuadPoints`.
fn unmovable_redaction() -> Vec<u8> {
    build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Redact /Rect [100 100 200 200] \
         /QuadPoints [100 200 200 200 100 100 200] >>"
            .into(),
    ])
}

#[test]
fn scale_pages_refuses_a_redaction_it_cannot_move_and_writes_nothing() {
    let input = tmp("in-redact.pdf");
    let output = tmp("out-redact.pdf");
    std::fs::write(&input, unmovable_redaction()).unwrap();
    let out = run(&[
        "scale-pages",
        input.to_str().unwrap(),
        "-o",
        output.to_str().unwrap(),
        "--size",
        "1224x1584",
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(9), "{stderr}");
    assert!(
        stderr.contains("page 1 has a redaction mark whose area can't be moved"),
        "{stderr}"
    );
    assert!(!output.exists());
    let _ = std::fs::remove_file(&input);
}

/// Two Letter pages sharing object 5 (a 0.05 mm/pt scale); object 6 already
/// carries the factor 0.025 that doubling page 1 needs.
fn shared_scale_pair() -> Vec<u8> {
    let measure = |c: &str| {
        format!(
            "<< /Type /Measure /Subtype /RL /R (s) \
             /X [<< /U (mm) /C {c} /F /D /D 100 >>] \
             /D [<< /U (mm) /C 1 >>] /A [<< /U (sq mm) /C 1 >>] >>"
        )
    };
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
         /VP [<< /Type /Viewport /BBox [0 0 612 792] /Measure 5 0 R >>] >>";
    build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
        page.into(),
        page.into(),
        measure("0.05"),
        measure("0.025"),
    ])
}

fn scale_first_page(input: &std::path::Path, output: &std::path::Path, choice: &str) -> Output {
    run(&[
        "scale-pages",
        input.to_str().unwrap(),
        "--pages",
        "1",
        "-o",
        output.to_str().unwrap(),
        "--size",
        "1224x1584",
        "--shared-measure",
        choice,
    ])
}

#[test]
fn shared_measure_flag_copies_or_reuses_and_prints_the_counts() {
    let input = tmp("in-shared.pdf");
    let output = tmp("out-shared.pdf");
    std::fs::write(&input, shared_scale_pair()).unwrap();

    let out = scale_first_page(&input, &output, "new");
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{stderr}");
    assert!(stderr.contains("0 rescaled in place, 1 copied"), "{stderr}");
    assert!(stdout.contains("measures_copied=1"), "{stdout}");

    let out = scale_first_page(&input, &output, "reuse=6");
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{stderr}");
    assert!(stdout.contains("measures_reused=1"), "{stdout}");

    let _ = std::fs::remove_file(&output);
    let _ = std::fs::remove_file(&input);
}

#[test]
fn shared_measure_reuse_of_a_scale_with_another_factor_exits_9() {
    let input = tmp("in-shared-bad.pdf");
    let output = tmp("out-shared-bad.pdf");
    std::fs::write(&input, shared_scale_pair()).unwrap();
    // Object 5 is 0.05, not the 0.025 the doubled page needs.
    let out = scale_first_page(&input, &output, "reuse=5");
    assert_eq!(out.status.code(), Some(9));
    assert!(!output.exists());
    let out = scale_first_page(&input, &output, "reuse=zero");
    assert_eq!(out.status.code(), Some(2));
    let _ = std::fs::remove_file(&input);
}

#[test]
fn matching_measures_lists_the_scales_for_a_factor_read_only() {
    let input = tmp("in-list.pdf");
    std::fs::write(&input, shared_scale_pair()).unwrap();
    let list = |factor: &str| {
        let out = run(&[
            "matching-measures",
            input.to_str().unwrap(),
            "--factor",
            factor,
        ]);
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let stdout = list("0.05");
    assert!(
        stdout.contains("measure 5 factor=0.05 unit=mm pages=1,2"),
        "{stdout}"
    );
    assert!(stdout.contains("matches=1"), "{stdout}");
    assert!(list("0.07").contains("matches=0"));
    assert_eq!(std::fs::read(&input).unwrap(), shared_scale_pair());
    let _ = std::fs::remove_file(&input);
}

#[test]
fn shared_measures_lists_what_a_scale_would_share_read_only() {
    let input = tmp("in-shared-q.pdf");
    std::fs::write(&input, shared_scale_pair()).unwrap();
    let query = |pages: &str| {
        let out = run(&[
            "matching-measures",
            input.to_str().unwrap(),
            "--shared-measures",
            "--pages",
            pages,
            "--size",
            "1224x1584",
        ]);
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let stdout = query("1");
    assert!(
        stdout.contains("measure 5 factor=0.025 unit=mm scaled=1 outside=2"),
        "{stdout}"
    );
    assert!(stdout.contains("shared=1"), "{stdout}");
    assert!(query("all").contains("shared=0"));
    assert_eq!(std::fs::read(&input).unwrap(), shared_scale_pair());
    let _ = std::fs::remove_file(&input);
}

#[test]
fn shared_viewport_and_annotation_copies_are_disclosed() {
    let page =
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /VP [5 0 R] /Annots [6 0 R] >>";
    let input = tmp("in-shared-objs.pdf");
    let output = tmp("out-shared-objs.pdf");
    std::fs::write(
        &input,
        build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
            page.into(),
            page.into(),
            "<< /Type /Viewport /BBox [0 0 612 792] >>".into(),
            "<< /Type /Annot /Subtype /Square /Rect [10 10 20 20] >>".into(),
        ]),
    )
    .unwrap();
    let out = scale_first_page(&input, &output, "new");
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{stderr}");
    assert!(
        stderr.contains("1 viewport(s) and 1 annotation(s)"),
        "{stderr}"
    );
    assert!(stdout.contains("viewports_copied=1"), "{stdout}");
    assert!(stdout.contains("annotations_copied=1"), "{stdout}");
    let _ = std::fs::remove_file(&output);
    let _ = std::fs::remove_file(&input);
}

#[test]
fn a_reply_repointed_to_a_copied_annotation_is_disclosed() {
    let head = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792]";
    let input = tmp("in-reply-link.pdf");
    let output = tmp("out-reply-link.pdf");
    std::fs::write(
        &input,
        build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
            format!("{head} /Annots [5 0 R 6 0 R] >>"),
            format!("{head} /Annots [5 0 R] >>"),
            "<< /Type /Annot /Subtype /Square /Rect [10 10 20 20] >>".into(),
            "<< /Type /Annot /Subtype /Text /Rect [30 30 40 40] /IRT 5 0 R >>".into(),
        ]),
    )
    .unwrap();
    let out = scale_first_page(&input, &output, "new");
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{stderr}");
    assert!(stderr.contains("1 reply or pop-up link(s)"), "{stderr}");
    assert!(stdout.contains("annotation_links_repointed=1"), "{stdout}");
    let _ = std::fs::remove_file(&output);
    let _ = std::fs::remove_file(&input);
}
