//! `pdfcer render-page` prints the renderer's notes to stderr, so a page the
//! renderer approximated is never silent.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Tests fail loudly.

use std::path::PathBuf;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

/// A 100 x 100 pt page stroking one wide line with a 0.001 pt dash.
fn write_pdf() -> PathBuf {
    let content = "20 w [0.001 0.001] 0 d 0 50 m 100 50 l S";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R >>".to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    buf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f\r\n");
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    let path = std::env::temp_dir().join(format!("pdfcer_render_notes_{}.pdf", std::process::id()));
    std::fs::write(&path, buf).unwrap();
    path
}

#[test]
fn an_averaged_dash_is_named_on_stderr() {
    let pdf = write_pdf();
    let png = pdf.with_extension("png");
    let out = Command::new(BIN)
        .arg("render-page")
        .arg(&pdf)
        .arg("-o")
        .arg(&png)
        .output()
        .expect("the binary runs");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(
        err.contains("render notes:") && err.contains("ink coverage"),
        "{err}"
    );
    let _ = std::fs::remove_file(&pdf);
    let _ = std::fs::remove_file(&png);
}
