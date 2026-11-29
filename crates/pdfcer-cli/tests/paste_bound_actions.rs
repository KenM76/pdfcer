//! `copy-field` and `paste-field` report the actions a field clip left out
//! because they named an object of the source document (ISO 32000-1
//! §12.6.4.2): a go-to-page button.

use std::path::Path;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

/// A one-page form whose button `go` jumps to page 1.
fn write_form(path: &Path) {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (go) /P 3 0 R \
         /Rect [100 600 200 630] /F 4 /A << /S /GoTo /D [3 0 R /Fit] >> >>",
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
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
    std::fs::write(path, buf).expect("write fixture");
}

fn run(args: &[&std::ffi::OsStr]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("run pdfcer");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_go_to_page_button_reports_its_left_out_action() {
    let dir = std::env::temp_dir().join(format!("pdfcer-bound-actions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let input = dir.join("in.pdf");
    let clip = dir.join("go.clip");
    let output = dir.join("out.pdf");
    write_form(&input);
    let (ok, out, err) = run(&[
        "copy-field".as_ref(),
        input.as_os_str(),
        "--name".as_ref(),
        "go".as_ref(),
        "-o".as_ref(),
        clip.as_os_str(),
    ]);
    assert!(ok, "copy-field failed: {err}");
    assert!(out.contains(" actions_dropped=1 "), "stdout: {out}");
    let (ok, out, err) = run(&[
        "paste-field".as_ref(),
        input.as_os_str(),
        "--clip".as_ref(),
        clip.as_os_str(),
        "--page".as_ref(),
        "1".as_ref(),
        "--rect".as_ref(),
        "100,100,200,130".as_ref(),
        "--as-new".as_ref(),
        "again".as_ref(),
        "--no-tooltip".as_ref(),
        "--copy-actions".as_ref(),
        "-o".as_ref(),
        output.as_os_str(),
    ]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ok, "paste-field failed: {err}");
    assert!(out.contains(" actions_dropped=1 "), "stdout: {out}");
    assert!(
        err.contains("1 action on the copied field \"go\" did not travel"),
        "{err}"
    );
}
