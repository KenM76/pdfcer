//! Damaged-structure recovery on the render path (`Pass 970.0`): a file
//! with one bad page-tree kid, or an under-reported trailer `/Size`, renders
//! the rest and says what it decided on stderr.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Tests fail loudly.

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

const PAGE: &str = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>";

/// A classic-xref file whose objects are numbered 1.. in order, with a
/// trailer `/Size` of `size` (`None` = the honest value).
fn write_pdf(tag: &str, bodies: &[&str], size: Option<usize>) -> PathBuf {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    let n = bodies.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    let size = size.unwrap_or(n);
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    let path = std::env::temp_dir().join(format!(
        "pdfcer_damaged_structure_{tag}_{}.pdf",
        std::process::id()
    ));
    std::fs::write(&path, pdf).unwrap();
    path
}

fn render(global: &[&str], pdf: &PathBuf, page: &str, tag: &str) -> (Output, String) {
    let png = std::env::temp_dir().join(format!(
        "pdfcer_damaged_structure_{tag}_{}.png",
        std::process::id()
    ));
    let out = Command::new(BIN)
        .args(global)
        .arg("render-page")
        .arg(pdf)
        .args(["--page", page, "-o"])
        .arg(&png)
        .output()
        .expect("the binary runs");
    let _ = std::fs::remove_file(png);
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    (out, err)
}

#[test]
fn a_bad_kid_is_skipped_and_named_and_the_rest_render() {
    let pdf = write_pdf(
        "kid",
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>",
            PAGE,
            "42",
            PAGE,
        ],
        None,
    );
    let (out, err) = render(&[], &pdf, "2", "kid");
    assert!(out.status.success(), "{err}");
    assert!(err.contains("page tree kid 4 0 skipped"), "{err}");
    let (out, _) = render(&[], &pdf, "3", "kid3");
    assert!(!out.status.success(), "only two pages remain");
    let _ = std::fs::remove_file(pdf);
}

#[test]
fn an_under_reported_size_keeps_the_page_tree_and_says_so() {
    let bodies = [
        "<< /Type /Catalog /Pages 3 0 R >>",
        "<< /Producer (x) >>",
        "<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 3 0 R /MediaBox [0 0 100 100] >>",
    ];
    let pdf = write_pdf("size", &bodies, Some(3));
    let (out, err) = render(&[], &pdf, "1", "size");
    assert!(out.status.success(), "{err}");
    assert!(
        err.contains("size_under_reported size=3 highest=4 kept=2"),
        "{err}"
    );
    let (out, err) = render(&["--on-malformed", "refuse"], &pdf, "1", "size_strict");
    assert!(
        !out.status.success(),
        "the literal Table 15 reading hides the tree"
    );
    assert!(err.contains("catalog /Pages missing"), "{err}");
    let _ = std::fs::remove_file(pdf);
}
