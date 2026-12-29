//! A file encrypted only for its attachments (ISO 32000-1 §7.6.5 `/EFF`):
//! the CLI opens it without a password, says how many attachments stay
//! locked, marks them in the listing and refuses to extract them.

use std::path::PathBuf;
use std::process::Command;

use pdfcer_model::crypto::test_support::{Shape, attachments_only_pdf};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcer-locked-att-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let p = dir.join(name);
    std::fs::write(&p, attachments_only_pdf(b"pw", Shape::EffOnly).unwrap()).expect("write");
    p
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(BIN).args(args).output().expect("pdfcer runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn keyless_open_discloses_lists_and_refuses() {
    let input = fixture("in.pdf");
    let input = input.to_str().unwrap();
    let (code, out, err) = run(&["extract-text", input]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Hello"), "{out}");
    assert!(
        err.contains("1 embedded file stream(s) stay encrypted"),
        "{err}"
    );

    let (code, out, err) = run(&["list-attachments", input]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("name=\"a.txt\"") && out.contains(" LOCKED"),
        "{out}"
    );
    assert!(out.contains("locked=1"), "{out}");

    let dest = fixture("out.bin").with_extension("bin");
    let _ = std::fs::remove_file(&dest);
    let (code, _, err) = run(&[
        "extract-attachment",
        "--name",
        "a.txt",
        "--output",
        dest.to_str().unwrap(),
        input,
    ]);
    assert_eq!(code, 9, "{err}");
    assert!(err.contains("open the document with its password"), "{err}");
    assert!(!dest.exists(), "no bytes written");
}

#[test]
fn password_unlocks_the_attachment() {
    let input = fixture("pw.pdf");
    let dest = input.with_file_name("pw.bin");
    let (code, out, err) = run(&[
        "--open-password",
        "pw",
        "extract-attachment",
        "--name",
        "a.txt",
        "--output",
        dest.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!err.contains("stay encrypted"), "{err}");
    assert_eq!(
        std::fs::read(&dest).unwrap(),
        pdfcer_model::crypto::test_support::ATTACHMENT
    );
}
