//! `--max-image-memory` and `--max-image-pixels` (decision 227): each moves
//! the boundary, the note names the way out (a pixel-cap refusal its
//! figures, a memory-budget reduction its sizes), and both verbs that take
//! the flags honour them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Tests fail loudly.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

/// A 100 x 100 pt page drawing one 64 x 64 DeviceGray image (4096 pixels)
/// over the whole page.
fn write_pdf(tag: &str) -> PathBuf {
    let samples: Vec<u8> = (0..64 * 64).map(|i| (i % 7 * 30) as u8).collect();
    let content = b"q 100 0 0 100 0 0 cm /Im0 Do Q";
    let mut image = format!(
        "<< /Type /XObject /Subtype /Image /Width 64 /Height 64 /ColorSpace /DeviceGray \
         /BitsPerComponent 8 /Length {} >>\nstream\n",
        samples.len()
    )
    .into_bytes();
    image.extend_from_slice(&samples);
    image.extend_from_slice(b"\nendstream");
    let mut contents = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    contents.extend_from_slice(content);
    contents.extend_from_slice(b"\nendstream");
    let objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
          /Resources << /XObject << /Im0 5 0 R >> >> >>"
            .to_vec(),
        contents,
        image,
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        pdf.extend_from_slice(o);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref = pdf.len();
    let n = objects.len() + 1;
    pdf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    let path = std::env::temp_dir().join(format!(
        "pdfcer_image_limits_{tag}_{}.pdf",
        std::process::id()
    ));
    std::fs::write(&path, pdf).unwrap();
    path
}

fn render(pdf: &Path, png: &Path, extra: &[&str]) -> (Output, String) {
    let out = Command::new(BIN)
        .arg("render-page")
        .arg(pdf)
        .args(extra)
        .arg("-o")
        .arg(png)
        .output()
        .expect("the binary runs");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    (out, err)
}

#[test]
fn the_memory_budget_moves_the_boundary_and_names_the_way_out() {
    let pdf = write_pdf("memory");
    let png = pdf.with_extension("png");

    let (low, err) = render(&pdf, &png, &["--max-image-memory", "1024"]);
    assert!(low.status.success(), "a reduction is not a failure: {err}");
    let reduced = std::fs::read(&png).unwrap();
    assert!(!err.contains("left out"), "{err}");
    assert!(
        err.contains("64x64 image decoded at ")
            && err.contains("to fit the memory budget (image/limit/memory-budget)"),
        "{err}"
    );
    assert!(err.contains("raise --max-image-memory"), "{err}");
    let counted = "pdfcer: note: 1 image(s) drawn at reduced size to fit the memory budget; \
                   largest 64x64 decoded at ";
    assert!(err.contains(counted), "{err}");
    assert!(
        err.contains("set by the operator"),
        "the budget is disclosed: {err}"
    );

    let (high, err) = render(&pdf, &png, &["--max-image-memory", "1048576"]);
    assert!(high.status.success(), "{err}");
    assert!(!err.contains("decoded at"), "{err}");
    assert!(!err.contains("reduced"), "no reduction, no line: {err}");
    assert_ne!(std::fs::read(&png).unwrap(), reduced, "drawn in full");
    std::fs::remove_file(&pdf).ok();
    std::fs::remove_file(&png).ok();
}

#[test]
fn the_pixel_cap_refuses_by_pixels_whatever_memory_allows() {
    let pdf = write_pdf("pixels");
    let png = pdf.with_extension("png");
    let args = ["--max-image-memory", "1gib", "--max-image-pixels", "4095"];
    let (out, err) = render(&pdf, &png, &args);
    assert!(out.status.success(), "{err}");
    assert!(
        err.contains("needs 4096 pixels against an allowed 4095 (image/limit/pixel-cap)"),
        "{err}"
    );
    assert!(err.contains("raise --max-image-pixels"), "{err}");

    let args = ["--max-image-memory", "1gib", "--max-image-pixels", "4096"];
    let (_, err) = render(&pdf, &png, &args);
    assert!(!err.contains("left out"), "{err}");
    std::fs::remove_file(&pdf).ok();
    std::fs::remove_file(&png).ok();
}

#[test]
fn export_image_honours_the_flags_too() {
    let pdf = write_pdf("export");
    let png = pdf.with_extension("png");
    let out = Command::new(BIN)
        .arg("export-image")
        .arg(&pdf)
        .args(["--max-image-pixels", "10", "--dpi", "72", "-o"])
        .arg(&png)
        .output()
        .expect("the binary runs");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(err.contains("image/limit/pixel-cap"), "{err}");
    assert!(
        !err.contains("reduced"),
        "a refusal is not a reduction: {err}"
    );

    let out = Command::new(BIN)
        .arg("export-image")
        .arg(&pdf)
        .args(["--max-image-memory", "1024", "--dpi", "72", "-o"])
        .arg(&png)
        .output()
        .expect("the binary runs");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    let counted = "1 image(s) drawn at reduced size to fit the memory budget; largest 64x64";
    assert!(err.contains(counted), "{err}");
    assert!(!err.contains("left out"), "{err}");
    std::fs::remove_file(&pdf).ok();
    std::fs::remove_file(&png).ok();
}

/// The settings file supplies both limits and each flag overrides its own.
/// Runs a copy of the binary from its own folder so the portable
/// `userdata/settings.txt` beside it is this test's alone; the memory
/// figure is set, so the machine is never asked.
#[test]
fn the_settings_file_supplies_the_limits_and_the_flags_override_it() {
    let pdf = write_pdf("settings");
    let dir = std::env::temp_dir().join(format!("pdfcer_image_limits_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("userdata")).unwrap();
    let exe = dir.join(Path::new(BIN).file_name().unwrap());
    std::fs::copy(BIN, &exe).unwrap();
    std::fs::write(
        dir.join("userdata/settings.txt"),
        "max_image_memory = 1gib\nmax_image_pixels = 100\n",
    )
    .unwrap();
    let png = dir.join("out.png");
    let run = |extra: &[&str]| {
        let out = Command::new(&exe)
            .arg("render-page")
            .arg(&pdf)
            .args(extra)
            .arg("-o")
            .arg(&png)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let err = run(&[]);
    assert!(
        err.contains("image memory budget 1gib (set by the operator), pixel cap 100"),
        "{err}"
    );
    assert!(
        err.contains("against an allowed 100 (image/limit/pixel-cap)"),
        "{err}"
    );
    let err = run(&["--max-image-pixels", "off"]);
    assert!(
        !err.contains("left out"),
        "the flag overrides the setting: {err}"
    );
    let err = run(&["--max-image-pixels", "off", "--max-image-memory", "1024"]);
    assert!(
        err.contains("to fit the memory budget (image/limit/memory-budget)"),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_file(&pdf).ok();
}

#[test]
fn an_unreadable_value_is_refused_by_flag_name() {
    let pdf = write_pdf("bad");
    let png = pdf.with_extension("png");
    for (flag, value) in [
        ("--max-image-memory", "plenty"),
        ("--max-image-pixels", "1.5"),
    ] {
        let (out, err) = render(&pdf, &png, &[flag, value]);
        assert!(!out.status.success(), "{flag} {value}: {err}");
        assert!(err.contains(flag), "{err}");
    }
    std::fs::remove_file(&pdf).ok();
    std::fs::remove_file(&png).ok();
}
