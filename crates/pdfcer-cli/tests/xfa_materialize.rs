//! `pdfcer xfa-materialize` writes a dynamic XFA form's computed pages into
//! the file, removes the form, and discloses the inference on stderr.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Command;

use super::xfa_layout::{PAGE, flowed, pdf_with_data};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

fn run(name: &str, bytes: &[u8], extra: &[&str]) -> (u8, String, String, Vec<u8>) {
    let dir = std::env::temp_dir().join(format!(
        "pdfcer-xfa-materialize-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.pdf");
    let output = dir.join("out.pdf");
    std::fs::write(&input, bytes).unwrap();
    let out = Command::new(BIN)
        .arg("xfa-materialize")
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .args(extra)
        .output()
        .unwrap();
    let written = std::fs::read(&output).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    (
        u8::try_from(out.status.code().unwrap()).unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        written,
    )
}

fn kind(bytes: &[u8]) -> String {
    static CALL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = CALL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("pdfcer-xfa-mat-kind-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("k.pdf");
    std::fs::write(&path, bytes).unwrap();
    let out = Command::new(BIN)
        .arg("list-fields")
        .arg(&path)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn writes_the_computed_pages_and_discloses_them() {
    let input = pdf_with_data(Some(&flowed()), "<f><a>Ken</a></f>");
    let (code, stdout, stderr, out) = run("ok", &input, &["--verify-undo"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.contains(" pages=2 replaced=1 images=0 fields_dropped=0 usage_rights_removed=0 "),
        "{stdout}"
    );
    assert!(stdout.contains("undo_identical=1"), "{stdout}");
    assert!(stderr.contains("pdfcer's layout"), "{stderr}");
    assert!(stderr.contains("not fillable"), "{stderr}");
    assert!(out.starts_with(&input), "an incremental save appends");
    let k = kind(&out);
    assert!(!k.contains("xfa_kind=dynamic"), "{k}");
    assert!(kind(&input).contains("xfa_kind=dynamic"));
}

#[test]
fn a_file_without_a_dynamic_form_exits_one() {
    let (code, _, stderr, out) = run("plain", &pdf_with_data(None, ""), &[]);
    assert_eq!(code, 1, "{stderr}");
    assert!(out.is_empty());
}

#[test]
fn font_dir_faces_are_embedded_refused_or_reported_missing() {
    let fonts = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/synthetic/xfa/fonts"
    );
    let template = format!(
        r#"<subform name="f" layout="tb">{PAGE}<draw name="s" w="200pt" h="20pt"><font typeface="Xfa Test Sans"/><value><text>Sans</text></value></draw><draw name="l" w="200pt" h="20pt"><font typeface="Xfa Test Locked"/><value><text>Locked</text></value></draw><draw name="m" w="200pt" h="20pt"><font typeface="Myriad Pro"/><value><text>Myriad</text></value></draw></subform>"#
    );
    let input = pdf_with_data(Some(&template), "<f/>");
    let (code, stdout, stderr, out) = run("fonts", &input, &["--font-dir", fonts]);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.contains("xfa-font base=XfaTestSans-Regular embedded=1"),
        "{stdout}"
    );
    assert!(
        stdout.contains("xfa-font base=XfaTestLocked-Regular embedded=0"),
        "{stdout}"
    );
    assert!(
        stderr.contains(r#"XFA typeface "Myriad Pro" is not among the supplied fonts"#),
        "{stderr}"
    );
    assert!(
        stderr.contains("font XfaTestLocked-Regular is referenced by name, not embedded (Restricted License embedding)"),
        "{stderr}"
    );
    let count = |n: &[u8]| out.windows(n.len()).filter(|w| *w == n).count();
    assert_eq!(count(b"/FontFile2"), 1);
}

#[test]
fn fillable_writes_form_fields_and_notes() {
    let template = format!(
        r#"<subform name="f" layout="tb">{PAGE}<field name="a" w="200pt" h="20pt"><ui><textEdit/></ui><calculate><script>1</script></calculate></field><field name="p" w="20pt" h="20pt"><ui><imageEdit/></ui></field></subform>"#
    );
    let input = pdf_with_data(Some(&template), "<f><a>Ken</a></f>");
    let (code, stdout, stderr, out) = run("fillable", &input, &["--fillable"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("field-note kind=script path="), "{stdout}");
    assert!(
        stdout.contains("field-note kind=flat:imageEdit path="),
        "{stdout}"
    );
    assert!(stdout.contains(" fields_written=1"), "{stdout}");
    assert!(
        stderr.contains("1 field(s) were written fillable"),
        "{stderr}"
    );
    assert!(kind(&out).contains("f[0].a[0]"), "{}", kind(&out));
}

fn to_pdfa(name: &str, bytes: &[u8], extra: &[&str]) -> (u8, String, String, Vec<u8>) {
    let dir =
        std::env::temp_dir().join(format!("pdfcer-to-pdfa-xfa-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.pdf");
    let output = dir.join("out.pdf");
    std::fs::write(&input, bytes).unwrap();
    let out = Command::new(BIN)
        .arg("to-pdfa")
        .arg(&input)
        .args(["--level", "2b", "--write-partial", "-o"])
        .arg(&output)
        .args(extra)
        .output()
        .unwrap();
    let written = std::fs::read(&output).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    (
        u8::try_from(out.status.code().unwrap()).unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        written,
    )
}

#[test]
fn to_pdfa_without_the_flag_leaves_a_dynamic_form_and_names_the_flag() {
    let input = pdf_with_data(Some(&flowed()), "<f><a>Ken</a></f>");
    let (_, stdout, stderr, out) = to_pdfa("plain", &input, &[]);
    assert!(stdout.contains("--materialize-xfa"), "{stdout}\n{stderr}");
    assert!(
        kind(&out).contains("xfa_kind=dynamic"),
        "{stdout}\n{stderr}"
    );
}

#[test]
fn to_pdfa_materialize_xfa_converts_the_computed_pages() {
    let input = pdf_with_data(Some(&flowed()), "<f><a>Ken</a></f>");
    let (code, stdout, stderr, out) =
        to_pdfa("mat", &input, &["--materialize-xfa", "--verify-undo"]);
    assert!(code == 0 || code == 18, "{code}\n{stdout}\n{stderr}");
    assert!(
        stdout.contains(
            "step: Wrote the dynamic XFA form's 2 computed page(s) over 1 placeholder page(s)"
        ),
        "{stdout}"
    );
    assert!(
        stdout.contains("note: The pages written are pdfcer's layout"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("dynamic XFA form: its pages are a placeholder"),
        "{stdout}"
    );
    assert!(!out.is_empty(), "{stderr}");
    assert!(!kind(&out).contains("xfa_kind=dynamic"), "{}", kind(&out));
    assert!(out.starts_with(&input), "an incremental save appends");
    assert!(stdout.contains("undo_identical=1"), "{stdout}");
}

#[test]
fn to_pdfa_materialize_xfa_is_a_no_op_without_a_dynamic_form() {
    let input = pdf_with_data(None, "");
    let (_, a, _, plain) = to_pdfa("noop-a", &input, &[]);
    let (_, b, _, flagged) = to_pdfa("noop-b", &input, &["--materialize-xfa"]);
    assert!(!b.contains("Wrote the dynamic XFA"), "{b}");
    let strip = |s: &str| {
        s.lines()
            .filter(|l| !l.contains("noop-"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(strip(&a), strip(&b));
    assert_eq!(plain.len(), flagged.len());
}
