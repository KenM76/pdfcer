//! `extract-attachment --cut` removes the file by its name-tree key, and
//! refuses before writing anything when that key cannot name one file.

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/attachments")
        .join(name)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcer-cut-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path
}

/// Exit code, stdout and stderr of `extract-attachment --name NAME --cut`.
fn cut(input: &str, name: &str, tag: &str) -> (i32, String, String, PathBuf, PathBuf) {
    let bytes = scratch(&format!("{tag}.bin"));
    let rest = scratch(&format!("{tag}.pdf"));
    let out = Command::new(BIN)
        .arg("extract-attachment")
        .arg(fixture(input))
        .args(["--name", name, "--output"])
        .arg(&bytes)
        .arg("--cut")
        .arg(&rest)
        .output()
        .expect("pdfcer runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        bytes,
        rest,
    )
}

#[test]
fn a_shared_key_is_refused_before_anything_is_written() {
    let (code, _, err, bytes, rest) = cut("duplicate-tree-key.pdf", "dup.txt", "shared");
    assert_eq!(code, 9, "{err}");
    assert!(
        err.contains("more than one attachment is filed under that name"),
        "{err}"
    );
    assert!(err.contains("nothing was copied, cut or removed"), "{err}");
    assert!(!bytes.exists(), "no extracted file");
    assert!(!rest.exists(), "no cut document");
}

#[test]
fn a_unique_key_beside_a_shared_one_is_cut() {
    let (code, out, err, bytes, rest) = cut("duplicate-tree-key.pdf", "unique.txt", "unique");
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("cut=1"), "{out}");
    assert_eq!(std::fs::read(bytes).expect("extracted"), b"only one\n");
    assert!(rest.exists());
}

/// The displayed name is the `/UF` string; the key in the tree is spelled
/// differently, and the cut must still find the entry.
#[test]
fn the_cut_finds_an_entry_whose_key_differs_from_its_name() {
    let (code, out, err, _, rest) = cut(
        "doc-level-unicode-name.pdf",
        "r\u{e9}sum\u{e9}-\u{3a3}.txt",
        "key",
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("cut=1"), "{out}");
    let listing = Command::new(BIN)
        .arg("list-attachments")
        .arg(&rest)
        .output()
        .expect("pdfcer runs");
    let listing = String::from_utf8_lossy(&listing.stdout).into_owned();
    assert!(listing.contains("attachments=0"), "{listing}");
}

#[test]
fn a_page_level_attachment_is_refused_before_anything_is_written() {
    let listing = Command::new(BIN)
        .arg("list-attachments")
        .arg(fixture("page-level-annot.pdf"))
        .output()
        .expect("pdfcer runs");
    let listing = String::from_utf8_lossy(&listing.stdout).into_owned();
    let name = listing
        .split("name=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("a listed name")
        .to_owned();

    let (code, _, err, bytes, rest) = cut("page-level-annot.pdf", &name, "page");
    assert_eq!(code, 9, "{err}");
    assert!(err.contains("lives on a page as an annotation"), "{err}");
    assert!(!bytes.exists(), "no extracted file");
    assert!(!rest.exists(), "no cut document");
}
