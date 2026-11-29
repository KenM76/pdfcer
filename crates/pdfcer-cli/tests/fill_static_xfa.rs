//! `fill-field` on a static-XFA hybrid also writes the XFA data and says so
//! (pdfcer-gui request G343).

use std::path::PathBuf;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

const XDP: &str = r#"<xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/"><template><subform name="form1"><field name="Name"/></subform></template><xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data><form1><Name>old</Name></form1></xfa:data></xfa:datasets></xdp:xdp>"#;

fn hybrid() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) /XFA 6 0 R >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Annots [5 0 R] >>".to_owned(),
        "<< /T (form1[0]) /Kids [5 0 R] >>".to_owned(),
        "<< /FT /Tx /T (Name[0]) /Parent 4 0 R /Type /Annot /Subtype /Widget /Rect [0 0 50 10] /P 3 0 R /V (old) >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{XDP}\nendstream", XDP.len()),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 7\n0000000000 65535 f \n");
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcer-fill-static-xfa-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir.join(name)
}

#[test]
fn a_fill_writes_both_halves_and_reports_the_xfa_write() {
    let input = scratch("in.pdf");
    let output = scratch("out.pdf");
    std::fs::write(&input, hybrid()).expect("write fixture");
    let out = Command::new(BIN)
        .args(["fill-field", input.to_str().expect("utf-8")])
        .args([
            "--set",
            "form1[0].Name[0]=Ada",
            "-o",
            output.to_str().expect("utf-8"),
        ])
        .output()
        .expect("pdfcer runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(
        stderr.contains("also wrote the form's XFA data"),
        "{stderr}"
    );
    assert!(!stderr.contains("NOT updated"), "{stderr}");
    let saved = std::fs::read(&output).expect("output");
    let text = String::from_utf8_lossy(&saved);
    assert!(
        text.contains("<Name>Ada</Name>"),
        "the datasets packet holds the value"
    );
}
