//! `pdfcer to-pdfa` claims PDF/A only for a file `validate-pdfa` passes,
//! refuses the claim (exit 18) otherwise, and refuses a signed input.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

fn path(tag: &str, ext: &str) -> PathBuf {
    std::env::temp_dir().join(format!("pdfcer_topdfa_{tag}_{}.{ext}", std::process::id()))
}

fn profile() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/icc-rgb/swap-rg.icc")
        .to_str()
        .unwrap()
        .to_owned()
}

/// One page drawing DeviceRGB, with `page` added to the page dictionary,
/// `catalog` to the catalog, `extra` objects from number 5, and an Info
/// dictionary last.
fn fixture(tag: &str, catalog: &str, page: &str, extra: &[&str]) -> PathBuf {
    let content = "1 0 0 rg 0 0 10 10 re f";
    let mut bodies = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 80] /Contents 4 0 R \
             /Resources << >> {page} >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    bodies.extend(extra.iter().map(|s| (*s).to_owned()));
    // An Info dictionary, so a save that sets the producer has one to change.
    bodies.push("<< /Title (t) >>".to_owned());
    let mut buf = b"%PDF-1.6\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {size} /Root 1 0 R /Info {} 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            size - 1
        )
        .as_bytes(),
    );
    let p = path(tag, "pdf");
    std::fs::write(&p, buf).unwrap();
    p
}

fn pdfcer(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).into_owned()
}

/// `validate-pdfa`'s verdict on `file`.
fn verdict(file: &Path, level: &str) -> String {
    let run = pdfcer(&["validate-pdfa", file.to_str().unwrap(), "--level", level]);
    let stdout = text(&run.stdout);
    let head = stdout.lines().next().unwrap_or_default().to_owned();
    head.split_whitespace()
        .find_map(|w| w.strip_prefix("verdict="))
        .unwrap_or_else(|| panic!("no verdict: {stdout}"))
        .to_owned()
}

#[test]
fn converts_and_claims_in_both_save_modes() {
    // 1b for the full rewrite: only PDF/A-1 requires Info to match the XMP
    // (MD-26, ISO 19005-1 §6.7.3), so only 1b fails if the save sets the
    // producer after the mirror was written.
    for (mode, level) in [("incremental", "2b"), ("full", "1b")] {
        let input = fixture(
            &format!("in-{mode}"),
            "/OpenAction 5 0 R",
            "",
            &["<< /S /JavaScript /JS (app.alert(1)) >>"],
        );
        let out = path(&format!("out-{mode}"), "pdf");
        let icc = profile();
        let run = pdfcer(&[
            "to-pdfa",
            input.to_str().unwrap(),
            "--level",
            level,
            "--icc",
            &icc,
            "--mode",
            mode,
            "-o",
            out.to_str().unwrap(),
        ]);
        let stdout = text(&run.stdout);
        assert_eq!(
            run.status.code(),
            Some(0),
            "{mode}: {stdout}{}",
            text(&run.stderr)
        );
        assert!(stdout.contains("claimed=1"), "{stdout}");
        assert!(stdout.contains("note: Removed /OpenAction"), "{stdout}");
        assert_ne!(
            verdict(&out, level),
            "fails",
            "{mode}: the saved file holds"
        );
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&out);
    }
}

#[test]
fn a_failing_result_is_refused_and_written_only_on_request() {
    let font = "/Resources << /Font << /F1 << /Type /Font /Subtype /Type1 \
                /BaseFont /Helvetica >> >> >>";
    let input = fixture("font", "", font, &[]);
    let out = path("font-out", "pdf");
    let icc = profile();
    let base = [
        "to-pdfa",
        input.to_str().unwrap(),
        "--level",
        "2b",
        "--icc",
        &icc,
        "-o",
        out.to_str().unwrap(),
    ];
    let run = pdfcer(&base);
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(18), "{stdout}");
    assert!(stdout.contains("claimed=0"), "{stdout}");
    assert!(!out.exists(), "a refused claim writes nothing");

    let mut partial = base.to_vec();
    partial.push("--write-partial");
    let run = pdfcer(&partial);
    assert_eq!(run.status.code(), Some(18));
    assert!(out.exists(), "--write-partial saves the steps");
    let saved = std::fs::read(&out).unwrap();
    assert!(
        !saved.windows(13).any(|w| w == b"pdfaid:part>2"),
        "no claim on a partial file"
    );
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn json_reports_the_claim() {
    let input = fixture("json", "", "", &[]);
    let out = path("json-out", "pdf");
    let icc = profile();
    let run = pdfcer(&[
        "to-pdfa",
        input.to_str().unwrap(),
        "--level",
        "1b",
        "--icc",
        &icc,
        "--json",
        "-o",
        out.to_str().unwrap(),
    ]);
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(0), "{stdout}");
    assert!(stdout.trim_start().starts_with('{'), "{stdout}");
    assert!(stdout.contains("\"level\": \"1b\""), "{stdout}");
    assert!(stdout.contains("\"claimed\": true"), "{stdout}");
    assert!(stdout.contains("\"written\": true"), "{stdout}");
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn a_signed_input_is_refused_unless_allowed() {
    let input = fixture(
        "signed",
        "/AcroForm << /Fields [6 0 R] >>",
        "",
        &[
            "<< /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 1 2 3] /Contents <00> >>",
            "<< /FT /Sig /T (s) /V 5 0 R >>",
        ],
    );
    let out = path("signed-out", "pdf");
    let icc = profile();
    let mut args = vec![
        "to-pdfa",
        input.to_str().unwrap(),
        "--level",
        "2b",
        "--icc",
        &icc,
        "-o",
        out.to_str().unwrap(),
    ];
    let run = pdfcer(&args);
    assert_eq!(run.status.code(), Some(9), "{}", text(&run.stderr));
    assert!(!out.exists());

    args.push("--allow-signed");
    let run = pdfcer(&args);
    let stdout = text(&run.stdout);
    assert!(stdout.contains("signature"), "{stdout}");
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn an_unreadable_profile_is_refused() {
    let input = fixture("noicc", "", "", &[]);
    let out = path("noicc-out", "pdf");
    let missing = path("missing", "icc");
    let run = pdfcer(&[
        "to-pdfa",
        input.to_str().unwrap(),
        "--level",
        "2b",
        "--icc",
        missing.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    assert_eq!(run.status.code(), Some(9));
    assert!(!out.exists());
    let _ = std::fs::remove_file(&input);
}

#[test]
fn remove_attachments_lets_a_1b_claim_through() {
    let input = fixture(
        "attach",
        "/Names << /EmbeddedFiles << /Names [(data.csv) 5 0 R] >> >>",
        "",
        &[
            "<< /Type /Filespec /F (data.csv) /EF << /F 6 0 R >> >>",
            "<< /Type /EmbeddedFile /Length 5 >>\nstream\na,b,c\nendstream",
        ],
    );
    let out = path("attach-out", "pdf");
    let icc = profile();
    let mut args = vec![
        "to-pdfa",
        input.to_str().unwrap(),
        "--level",
        "1b",
        "--icc",
        &icc,
        "-o",
        out.to_str().unwrap(),
    ];
    let run = pdfcer(&args);
    assert_eq!(run.status.code(), Some(18), "{}", text(&run.stdout));
    assert!(!out.exists());

    args.push("--remove-attachments");
    let run = pdfcer(&args);
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("claimed=1"), "{stdout}");
    assert!(
        stdout.contains("data.csv"),
        "the removal is listed: {stdout}"
    );
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn a_1b_conversion_flattens_a_transparency_group() {
    let input = fixture(
        "group",
        "",
        "/Group << /S /Transparency /CS /DeviceRGB >>",
        &[],
    );
    let out = path("group-out", "pdf");
    let icc = profile();
    let run = pdfcer(&[
        "to-pdfa",
        input.to_str().unwrap(),
        "--level",
        "1b",
        "--icc",
        &icc,
        "-o",
        out.to_str().unwrap(),
    ]);
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(0), "{stdout}{}", text(&run.stderr));
    assert!(
        stdout.contains("step: Flattened transparency on 1 of 1 page(s)."),
        "{stdout}"
    );
    assert!(stdout.contains("claimed=1"), "{stdout}");
    assert_ne!(verdict(&out, "1b"), "fails", "the saved file holds");
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn a_default_icc_covers_device_cmyk_at_2b() {
    let form = "0 0 0 1 k 0 0 5 5 re f";
    let appearance = format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Resources << >> \
         /Length {} >>\nstream\n{form}\nendstream",
        form.len()
    );
    let input = fixture(
        "cmyk",
        "",
        "/Annots [5 0 R]",
        &[
            "<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] /F 4 /AP << /N 6 0 R >> >>",
            &appearance,
        ],
    );
    let out = path("cmyk-out", "pdf");
    let icc = profile();
    let cmyk = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/icc-rgb/dest-cmyk.icc");
    let run = pdfcer(&[
        "to-pdfa",
        input.to_str().unwrap(),
        "--level",
        "2b",
        "--icc",
        &icc,
        "--default-icc",
        cmyk.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
    ]);
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(0), "{stdout}{}", text(&run.stderr));
    assert!(
        stdout.contains("step: Added 1 default colour space(s)"),
        "{stdout}"
    );
    assert!(!stdout.contains("PAI-CS-5"), "{stdout}");
    assert!(stdout.contains("claimed=1"), "{stdout}");
    assert_ne!(verdict(&out, "2b"), "fails", "the saved file holds");
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn remove_signatures_converts_a_certified_input() {
    let input = fixture(
        "certified",
        "/AcroForm << /Fields [6 0 R] /SigFlags 3 >> /Perms << /DocMDP 5 0 R >>",
        "",
        &[
            "<< /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 1 2 3] /Contents <00> \
             /Reference [<< /Type /SigRef /TransformMethod /DocMDP \
             /TransformParams << /P 1 >> >>] >>",
            "<< /FT /Sig /T (s) /V 5 0 R >>",
        ],
    );
    let out = path("certified-out", "pdf");
    let icc = profile();
    let run = pdfcer(&[
        "to-pdfa",
        input.to_str().unwrap(),
        "--level",
        "2b",
        "--icc",
        &icc,
        "--remove-signatures",
        "-o",
        out.to_str().unwrap(),
    ]);
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(0), "{stdout}{}", text(&run.stderr));
    assert!(
        stdout.contains("Removed the signature of field s"),
        "{stdout}"
    );
    assert!(stdout.contains("no longer signed"), "{stdout}");
    let doc = pdfcer_model::document::Document::load(&out).expect("loads");
    let edit = pdfcer_core::edit::EditSession::new(doc);
    assert_eq!(edit.signing().signature_census().signatures, 0);
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&out);
}
