//! `detach-file`, `extract-attachment --cut` and `attach-file` say when a
//! file is still in the document and which file they replaced.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A one-page PDF listing object 6 under the key `k`, shown as `a.txt`, with
/// a file attachment annotation on the page using it too when `shared`.
fn document(shared: bool) -> Vec<u8> {
    let annots = if shared {
        "/Annots [<< /Type /Annot /Subtype /FileAttachment /Rect [1 1 9 9] /FS 6 0 R >>]"
    } else {
        ""
    };
    let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 99 99] {annots} >>");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Names << /EmbeddedFiles << /Names [(k) 6 0 R] >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        &page,
        "null",
        "null",
        "<< /Type /Filespec /F (a.txt) /UF (a.txt) /EF << /F 7 0 R >> >>",
        "<< /Type /EmbeddedFile /Length 3 >>\nstream\nOLD\nendstream",
    ];
    let mut out = "%PDF-1.7\n".to_owned();
    let mut xref = "xref\n0 8\n0000000000 65535 f\r\n".to_owned();
    for (at, body) in objects.iter().enumerate() {
        xref.push_str(&format!("{:010} 00000 n\r\n", out.len()));
        out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", at + 1));
    }
    let start = out.len();
    out.push_str(&format!(
        "{xref}trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n"
    ));
    out.into_bytes()
}

/// A fresh folder holding `in.pdf`.
fn folder(tag: &str, shared: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pdfcer-attach-outcome-{}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(dir.join("in.pdf"), document(shared)).expect("input");
    std::fs::write(dir.join("a.txt"), "NEW").expect("file");
    dir
}

/// Run `pdfcer` in `dir`: stdout and stderr of a run that succeeds.
fn run(dir: &Path, args: &[&str]) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_pdfcer"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("pdfcer runs");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    assert!(out.status.success(), "{}", text(&out.stderr));
    (text(&out.stdout), text(&out.stderr))
}

#[test]
fn a_detach_says_which_page_still_has_the_file() {
    let dir = folder("detach", true);
    let args = [
        "detach-file",
        "in.pdf",
        "--name",
        "a.txt",
        "--apply",
        "--output",
        "out.pdf",
    ];
    let (out, err) = run(&dir, &args);
    assert!(
        out.contains("still_in_document=1 still_on_pages=1"),
        "{out}"
    );
    assert!(err.contains("attached to page 1"), "{err}");
    let (rows, _) = run(&dir, &["list-attachments", "out.pdf"]);
    assert!(rows.contains("kind=page:1"), "{rows}");
    assert!(!rows.contains("kind=document"), "{rows}");
}

#[test]
fn a_detach_that_frees_the_file_says_it_is_gone() {
    let dir = folder("freed", false);
    let (out, err) = run(&dir, &["detach-file", "in.pdf", "--name", "a.txt"]);
    assert!(out.contains("still_in_document=0"), "{out}");
    assert!(!err.contains("STILL IN"), "{err}");
}

#[test]
fn a_cut_says_which_page_still_has_the_file() {
    let dir = folder("cut", true);
    let args = [
        "extract-attachment",
        "in.pdf",
        "--name",
        "a.txt",
        "--output",
        "x.bin",
        "--cut",
        "out.pdf",
    ];
    let (out, err) = run(&dir, &args);
    assert!(
        out.contains("still_in_document=1 still_on_pages=1"),
        "{out}"
    );
    assert!(err.contains("attached to page 1"), "{err}");
}

#[test]
fn an_attach_names_the_file_it_replaced() {
    let dir = folder("replace", true);
    let (out, err) = run(&dir, &["attach-file", "in.pdf", "--file", "a.txt"]);
    assert!(
        out.contains(r#"key="k" replaced=1 still_in_document=1"#),
        "{out}"
    );
    assert!(err.contains(r#"REPLACED the attachment "a.txt""#), "{err}");
    assert!(err.contains(r#"the replaced "a.txt" is off"#), "{err}");
}

#[test]
fn an_attach_under_a_taken_key_replaces_nothing() {
    let dir = folder("fresh", false);
    let (out, err) = run(
        &dir,
        &["attach-file", "in.pdf", "--file", "a.txt", "--name", "k"],
    );
    assert!(out.contains(r#"key="k (2)" replaced=0"#), "{out}");
    assert!(!err.contains("REPLACED"), "{err}");
}
