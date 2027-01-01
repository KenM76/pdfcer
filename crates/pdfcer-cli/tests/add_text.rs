//! # `pdfcer add-text` integration tests (Pass 16.0 / FF-D)
//!
//! Black-box tests over the **real binary** for add-new-page-text. They assert
//! the process contract a script depends on — exit codes, the stable report
//! lines, the verbatim disclosures — across the three committed
//! `fixtures/synthetic/addtext/` fixtures (provenance: that directory's
//! `PROVENANCE.md`). Each acceptance clause of decision 016 §6's 16.0 slice has
//! a test here:
//!
//! - a plain add succeeds, the incremental output keeps the original bytes as a
//!   prefix, the report discloses `provenance=Bundled`, and the output RENDERS
//!   (R59) via `render-page`;
//! - a glyph the face lacks is REFUSED by name (exit `EDIT_REFUSED`), no output;
//! - a tagged page emits the R73 untagged disclosure;
//! - an inherited-`/Resources` page discloses the inheritance-safe add;
//! - `--font Times-Roman` writes that exact `/BaseFont`;
//! - a `--font-dir` face lifts the disclosed provenance to `Supplied`;
//! - an enforced-DocMDP certified document REFUSES add-text — point and box —
//!   by name (exit `EDIT_REFUSED`, no output), the §12.8.4 add-markup mirror.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");
/// `exit::EDIT_REFUSED` in the CLI's stable exit-code contract.
const EDIT_REFUSED: i32 = 9;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/synthetic/addtext")
}

fn fixture(name: &str) -> PathBuf {
    fixtures_dir().join(name)
}

fn temp_path(tag: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("pdfcer_add_{tag}_{}_{n}.pdf", std::process::id()))
}

fn run_add(args: &[&str]) -> Output {
    Command::new(BIN)
        .arg("add-text")
        .args(args)
        .output()
        .expect("the binary runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn plain_add_succeeds_incremental_bundled_and_renders() {
    let out_path = temp_path("plain");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--at",
        "100,650",
        "--text",
        "Hello world",
        "--size",
        "14",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "exit 0: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("provenance=Bundled"), "{text}");
    assert!(text.contains("base_font=Helvetica"), "{text}");
    assert!(text.contains("font_resource=/pdfceF1"), "{text}");

    // The incremental save keeps every untouched object byte-identical: the
    // original file is a byte-prefix of the output.
    let orig = std::fs::read(fixture("plain.pdf")).unwrap();
    let edited = std::fs::read(&out_path).unwrap();
    assert!(
        edited.starts_with(&orig),
        "output must be an incremental append"
    );
    assert!(edited.len() > orig.len());

    // R59: the output renders without error (and the added run rasterizes).
    let png = temp_path("plain").with_extension("png");
    let render = Command::new(BIN)
        .arg("render-page")
        .args([
            out_path.to_str().unwrap(),
            "--page",
            "1",
            "-o",
            png.to_str().unwrap(),
        ])
        .output()
        .expect("render runs");
    assert!(
        render.status.success(),
        "render exit 0: {}",
        stderr(&render)
    );
    assert!(png.exists(), "a PNG was written");

    let _ = std::fs::remove_file(out_path);
    let _ = std::fs::remove_file(png);
}

#[test]
fn missing_glyph_is_refused_by_name() {
    let out_path = temp_path("bad");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--at",
        "100,650",
        "--text",
        "hi \u{4E2D}", // a CJK char outside WinAnsi's single-byte repertoire
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(EDIT_REFUSED), "refusal is exit 9");
    let err = stderr(&out);
    assert!(err.contains("R-INV-1"), "named refusal: {err}");
    assert!(!out_path.exists(), "a refused add writes nothing");
}

#[test]
fn tagged_page_add_discloses_untagged() {
    let out_path = temp_path("tag");
    let out = run_add(&[
        fixture("tagged.pdf").to_str().unwrap(),
        "--at",
        "120,600",
        "--text",
        "Added tagged",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "exit 0: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("tagged_untagged=true"), "{text}");
    assert!(
        text.contains("untagged page content") && text.contains("R73"),
        "the R73 disclosure must be surfaced: {text}"
    );
    let _ = std::fs::remove_file(out_path);
}

#[test]
fn inherited_resources_add_discloses_the_inheritance_safe_recipe() {
    let out_path = temp_path("inh");
    let out = run_add(&[
        fixture("inherited-resources.pdf").to_str().unwrap(),
        "--at",
        "120,600",
        "--text",
        "Added here",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "exit 0: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("gave_page_own_resources=true"), "{text}");
    assert!(
        text.contains("INHERITED") && text.contains("NOT modified"),
        "the inheritance-safe disclosure must be surfaced: {text}"
    );
    let _ = std::fs::remove_file(out_path);
}

#[test]
fn chosen_standard_14_face_is_written() {
    let out_path = temp_path("times");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--at",
        "100,650",
        "--text",
        "Times please",
        "--font",
        "Times-Roman",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "exit 0: {}", stderr(&out));
    assert!(
        stdout(&out).contains("base_font=Times-Roman"),
        "{}",
        stdout(&out)
    );
    let bytes = std::fs::read(&out_path).unwrap();
    assert!(
        String::from_utf8_lossy(&bytes).contains("/BaseFont /Times-Roman"),
        "the chosen face must be written into the font dict"
    );
    let _ = std::fs::remove_file(out_path);
}

#[test]
fn bad_font_name_is_a_clean_refusal() {
    let out_path = temp_path("badfont");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--at",
        "100,650",
        "--text",
        "x",
        "--font",
        "Arial", // not a Standard-14 spelling
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(EDIT_REFUSED));
    assert!(stderr(&out).contains("not a Standard-14 BaseFont name"));
    assert!(!out_path.exists());
}

#[test]
fn bad_at_coordinate_is_a_clean_refusal() {
    let out_path = temp_path("badat");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--at",
        "100",
        "--text",
        "x",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(EDIT_REFUSED));
    assert!(stderr(&out).contains("--at expects"));
    assert!(!out_path.exists());
}

#[test]
fn boxed_add_wraps_renders_and_is_incremental() {
    // BOXED mode (16.1): wrap to a 40pt-wide box, then R59-render the output.
    let out_path = temp_path("box");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--box",
        "72,600,40,120",
        "--align",
        "left",
        "--font",
        "Courier",
        "--size",
        "10",
        "--text",
        "wrap this text into the box",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "exit 0: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("mode=boxed"), "{text}");
    assert!(text.contains("align=left"), "{text}");
    assert!(text.contains("wrapped_lines="), "{text}");

    // Incremental append: the original is a byte-prefix of the output.
    let orig = std::fs::read(fixture("plain.pdf")).unwrap();
    let edited = std::fs::read(&out_path).unwrap();
    assert!(edited.starts_with(&orig), "boxed add must be incremental");

    // R59: the wrapped output renders.
    let png = temp_path("box").with_extension("png");
    let render = Command::new(BIN)
        .arg("render-page")
        .args([
            out_path.to_str().unwrap(),
            "--page",
            "1",
            "-o",
            png.to_str().unwrap(),
        ])
        .output()
        .expect("render runs");
    assert!(
        render.status.success(),
        "render exit 0: {}",
        stderr(&render)
    );
    assert!(png.exists());

    let _ = std::fs::remove_file(out_path);
    let _ = std::fs::remove_file(png);
}

#[test]
fn boxed_justified_surfaces_the_alignment() {
    let out_path = temp_path("boxj");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--box",
        "72,600,60,120",
        "--align",
        "justify",
        "--font",
        "Courier",
        "--size",
        "10",
        "--text",
        "aa aa aa aa",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "exit 0: {}", stderr(&out));
    assert!(stdout(&out).contains("align=justified"), "{}", stdout(&out));
    // The justified line's TJ slack is in the appended stream bytes.
    let bytes = std::fs::read(&out_path).unwrap();
    assert!(
        String::from_utf8_lossy(&bytes).contains("] TJ"),
        "a justified line is a TJ array"
    );
    let _ = std::fs::remove_file(out_path);
}

#[test]
fn at_and_box_are_mutually_exclusive() {
    let out_path = temp_path("both");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--at",
        "72,700",
        "--box",
        "72,600,40,120",
        "--text",
        "x",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(EDIT_REFUSED));
    assert!(stderr(&out).contains("mutually exclusive"));
    assert!(!out_path.exists());
}

#[test]
fn neither_at_nor_box_is_refused() {
    let out_path = temp_path("none");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--text",
        "x",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(EDIT_REFUSED));
    assert!(stderr(&out).contains("needs a placement"));
    assert!(!out_path.exists());
}

#[test]
fn bad_box_geometry_is_a_clean_refusal() {
    let out_path = temp_path("badbox");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--box",
        "72,600,40", // only three components
        "--text",
        "x",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(EDIT_REFUSED));
    assert!(stderr(&out).contains("--box expects"));
    assert!(!out_path.exists());
}

#[test]
fn supplied_font_dir_lifts_provenance_to_supplied() {
    // Copy the in-repo Foxit CFF into a temp dir as `Helvetica.cff` so
    // --font-dir registers a `Helvetica` face (decision 012).
    // Per-call-unique temp dir (pid = binary-safe, atomic `N` = thread-safe) so
    // no two concurrent tests share this scratch dir. See `temp_path` above.
    let font_dir = {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("pdfcer_afd_{}_{n}", std::process::id()))
    };
    std::fs::create_dir_all(&font_dir).unwrap();
    let cff =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../pdfcer-render/assets/fonts/FoxitSans.cff");
    std::fs::copy(&cff, font_dir.join("Helvetica.cff")).unwrap();

    let out_path = temp_path("sup");
    let out = run_add(&[
        fixture("plain.pdf").to_str().unwrap(),
        "--at",
        "100,650",
        "--text",
        "Supplied face",
        "--font-dir",
        font_dir.to_str().unwrap(),
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "exit 0: {}", stderr(&out));
    assert!(
        stdout(&out).contains("provenance=Supplied"),
        "{}",
        stdout(&out)
    );

    let _ = std::fs::remove_file(out_path);
    let _ = std::fs::remove_dir_all(font_dir);
}

#[test]
fn certified_document_refuses_point_add_by_name() {
    // FF-D follow-up: adding page content to a PDF whose enforced DocMDP
    // certification forbids structural changes is REFUSED (§12.8.4), the same
    // as `EditSession::add_markup` — a clean named non-zero exit, no output.
    let out_path = temp_path("cert_point");
    let out = run_add(&[
        fixture("certified-locked.pdf").to_str().unwrap(),
        "--at",
        "100,650",
        "--text",
        "should be blocked",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(
        out.status.code(),
        Some(EDIT_REFUSED),
        "an enforced-certified doc refuses add-text with EDIT_REFUSED: {}",
        stderr(&out)
    );
    let err = stderr(&out);
    assert!(
        err.contains("certification signature") && err.contains("12.8.4"),
        "the refusal cites the certification and §12.8.4: {err}"
    );
    assert!(!out_path.exists(), "a refused add writes nothing");
}

#[test]
fn certified_document_refuses_box_add_by_name() {
    // The boxed placement path shares the same guard — likewise refused.
    let out_path = temp_path("cert_box");
    let out = run_add(&[
        fixture("certified-locked.pdf").to_str().unwrap(),
        "--box",
        "72,600,180,120",
        "--text",
        "should be blocked",
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(
        out.status.code(),
        Some(EDIT_REFUSED),
        "a boxed add to an enforced-certified doc is refused: {}",
        stderr(&out)
    );
    assert!(stderr(&out).contains("certification signature"));
    assert!(!out_path.exists());
}

/// The object number after the first `key` (`/FontFile2 12 0 R` -> 12; a digit
/// suffix on the key itself is skipped).
fn referenced_number(text: &str, key: &str) -> String {
    let at = text.find(key).unwrap_or_else(|| panic!("{key} missing")) + key.len();
    let rest = text[at..].trim_start_matches(|c: char| c.is_ascii_digit());
    rest.trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect()
}

/// An embedded face takes four numbers after the font's; the overlay wrapper
/// on a page that leaves a `cm` in effect must be numbered after them, not on
/// top of them. The font's descriptor and program are intact, the wrapper is
/// present once, and the output reopens.
#[test]
fn embedded_face_and_overlay_wrapper_do_not_share_numbers() {
    let stream = |s: &str| format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len());
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Contents [4 0 R] /Resources << >> >>"
            .to_owned(),
        stream("1.1 0 0 1.1 0 0 cm"),
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = pdf.len();
    pdf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    let input = temp_path("zoomed_in");
    std::fs::write(&input, &pdf).unwrap();
    let donor = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/text/subset-donor.ttf");

    let out_path = temp_path("zoomed_embed");
    let out = run_add(&[
        input.to_str().unwrap(),
        "--at",
        "100,300",
        "--text",
        "CAB",
        "--embed-font",
        donor.to_str().unwrap(),
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "exit 0: {}", stderr(&out));
    let bytes = std::fs::read(&out_path).unwrap();
    let appended = String::from_utf8_lossy(&bytes[pdf.len()..]).into_owned();
    assert_eq!(appended.matches("%pdfcer overlay wrap: save").count(), 1);
    // A number collision overwrites rather than duplicates, so check that the
    // objects the font points at are still the font's.
    for (key, expect) in [
        ("/FontDescriptor", "/Type /FontDescriptor"),
        ("/FontFile", "stream"),
    ] {
        let num = referenced_number(&appended, key);
        let def = format!("\n{num} 0 obj");
        let body = &appended[appended.find(&def).expect("defined") + def.len()..];
        let body = &body[..body.find("endobj").expect("closed")];
        assert!(
            body.contains(expect) && !body.contains("overlay wrap"),
            "{key} -> {num} is not the font's object: {body:.200}"
        );
    }

    let info = Command::new(BIN)
        .args(["extract-text", out_path.to_str().unwrap()])
        .output()
        .expect("the binary runs");
    assert!(info.status.success(), "reopens: {}", stderr(&info));
    assert!(stdout(&info).contains("CAB"), "{}", stdout(&info));
    let _ = std::fs::remove_file(out_path);
    let _ = std::fs::remove_file(input);
}

/// `--ocr-layer` writes the run inside pdfcer's OCR-layer marker, invisible,
/// recorded under its engine; an explicit `--render-mode` still wins.
#[test]
fn ocr_layer_marks_the_run_and_writes_it_invisible() {
    let marked = |extra: &[&str]| {
        let out_path = temp_path("ocr_layer");
        let input = fixture("plain.pdf");
        let mut args = vec![input.to_str().unwrap(), "--at", "72,500", "--text", "TOTAL"];
        args.extend_from_slice(extra);
        args.extend(["--output", out_path.to_str().unwrap()]);
        let out = run_add(&args);
        assert!(out.status.success(), "{}", stderr(&out));
        let bytes = String::from_utf8_lossy(&std::fs::read(&out_path).unwrap()).into_owned();
        let _ = std::fs::remove_file(out_path);
        (stdout(&out), bytes)
    };
    let (report, bytes) = marked(&["--ocr-layer"]);
    assert!(report.contains("ocr_layer=\"manual\""), "{report}");
    assert!(bytes.contains("/pdfc_OCR"), "the marker is written");
    assert!(bytes.contains("/Engine (manual)"));
    assert!(bytes.contains("3 Tr"), "OCR text is invisible");

    let (_, bytes) = marked(&["--ocr-layer", "tess", "--render-mode", "0"]);
    assert!(bytes.contains("/Engine (tess)"));
    assert!(bytes.contains("0 Tr") && !bytes.contains("3 Tr"));
}

#[test]
fn point_text_reports_a_leading_and_alignment_it_did_not_apply() {
    let out_path = temp_path("pointlead");
    let base = [
        fixture("plain.pdf").to_str().unwrap().to_owned(),
        "--at".to_owned(),
        "100,650".to_owned(),
        "--text".to_owned(),
        "hi".to_owned(),
        "-o".to_owned(),
        out_path.to_str().unwrap().to_owned(),
    ];
    let with = |extra: &[&str]| -> Output {
        let args: Vec<&str> = base
            .iter()
            .map(String::as_str)
            .chain(extra.iter().copied())
            .collect();
        run_add(&args)
    };
    let out = with(&["--leading", "20", "--align", "right"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let s = stdout(&out);
    assert!(s.contains("leading 20.00pt was NOT applied"), "{s}");
    assert!(s.contains("alignment right was NOT applied"), "{s}");
    let _ = std::fs::remove_file(&out_path);

    let out = with(&["--leading=-2"]);
    assert_eq!(out.status.code(), Some(EDIT_REFUSED));
    assert!(
        stderr(&out).contains("is not a positive, finite"),
        "{}",
        stderr(&out)
    );
    assert!(!out_path.exists(), "a refused add writes nothing");
}
