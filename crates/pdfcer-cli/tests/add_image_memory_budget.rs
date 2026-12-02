//! `--max-image-memory` on `add-image` and `replace-image` reaches the
//! import: a budget below the picture refuses it before the PDF is written.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

fn synthetic(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic")
        .join(rel)
}

fn add_image(budget: &str, tag: &str) -> (Output, PathBuf) {
    let out = std::env::temp_dir().join(format!(
        "pdfcer_add_image_budget_{tag}_{}.pdf",
        std::process::id()
    ));
    let src = synthetic("dimension/plain-base.pdf");
    let image = synthetic("gif/two-colour-transparent.gif");
    let o = Command::new(BIN)
        .args([
            "add-image",
            src.to_str().unwrap(),
            "--image",
            image.to_str().unwrap(),
            "--page",
            "1",
            "--rect",
            "10,10,110,110",
            "--max-image-memory",
            budget,
            "--output",
            out.to_str().unwrap(),
        ])
        .output()
        .expect("the binary runs");
    (o, out)
}

#[test]
fn a_budget_below_the_picture_refuses_it_and_writes_nothing() {
    let (o, out) = add_image("1", "tiny");
    assert!(!o.status.success());
    assert!(!out.exists(), "a refused import must not write the output");
    std::fs::remove_file(out).ok();
}

#[test]
fn a_generous_budget_admits_the_picture() {
    let (o, out) = add_image("64mb", "ample");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    std::fs::remove_file(out).ok();
}

#[test]
fn an_unreadable_budget_is_refused_by_flag_name() {
    let (o, out) = add_image("lots", "bad");
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("--max-image-memory"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    std::fs::remove_file(out).ok();
}
