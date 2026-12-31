//! The render limits as operator settings (decision 246): each `--max-*`
//! flag moves its limit, `--no-limits` lifts them all, the saved settings
//! file carries them, and a limit that shaped a page is named with its
//! value and the flag that raises it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Tests fail loudly.

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

/// A 100 pt page filled by a type 1 shading whose type 4 function runs
/// about 85 steps per sample.
fn write_pdf(dir: &Path) -> PathBuf {
    let program = format!("{{ pop pop {} 0.5 }}", "1 pop ".repeat(40));
    let function = format!(
        "<< /FunctionType 4 /Domain [0 1 0 1] /Range [0 1] /Length {} >>\nstream\n{program}\nendstream",
        program.len()
    );
    let content = "/Sh0 sh";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Shading << /Sh0 \
         << /ShadingType 1 /ColorSpace /DeviceGray /Domain [0 1 0 1] \
         /Matrix [100 0 0 100 0 0] /Function 5 0 R >> >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        function,
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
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
    let path = dir.join("shaded.pdf");
    std::fs::write(&path, pdf).unwrap();
    path
}

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("pdfcer_render_limits_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run `exe` with `args`; (success, stdout, stderr).
fn run(exe: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(exe)
        .args(args)
        .output()
        .expect("the binary runs");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn render(exe: &Path, pdf: &Path, extra: &[&str]) -> (bool, String) {
    let png = pdf.with_extension("png");
    let mut args = vec![
        "render-page",
        pdf.to_str().unwrap(),
        "-o",
        png.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    let (ok, _, err) = run(exe, &args);
    (ok, err)
}

#[test]
fn the_engine_and_the_settings_file_name_the_same_limits() {
    assert_eq!(
        pdfcer_render::RenderLimits::NAMES,
        pdfcer_settings::RENDER_LIMIT_KEYS
    );
}

#[test]
fn a_flag_moves_its_limit_and_the_note_names_the_way_out() {
    let dir = scratch("flags");
    let pdf = write_pdf(&dir);
    let exe = Path::new(BIN);

    let (ok, err) = render(exe, &pdf, &[]);
    assert!(ok, "{err}");
    assert!(!err.contains("render limits"), "defaults are silent: {err}");
    assert!(!err.contains("limit ("), "{err}");

    let (ok, err) = render(exe, &pdf, &["--max-ps-steps", "20"]);
    assert!(ok, "a capped page is not a failure: {err}");
    assert!(
        err.contains("render limits changed: max_ps_steps 20"),
        "{err}"
    );
    assert!(
        err.contains("the max_ps_steps limit (20) shaped this page; raise it with --max-ps-steps"),
        "{err}"
    );

    let (ok, err) = render(exe, &pdf, &["--no-limits"]);
    assert!(ok, "{err}");
    assert!(
        err.contains("render limits off; depth, nesting and cycle guards stay on"),
        "{err}"
    );
    assert!(!err.contains("shaped this page"), "{err}");

    let (ok, err) = render(exe, &pdf, &["--max-ps-steps", "lots"]);
    assert!(
        !ok,
        "a mistyped limit is refused, not run under the default"
    );
    assert!(err.contains("--max-ps-steps"), "{err}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_saved_limit_is_used_and_shown() {
    // A copy of the binary keeps its portable settings folder private to
    // this test.
    let dir = scratch("saved");
    let exe = dir.join(Path::new(BIN).file_name().unwrap());
    std::fs::copy(BIN, &exe).unwrap();
    let pdf = write_pdf(&dir);

    let (ok, out, err) = run(&exe, &["render-limits", "set", "max_ps_steps", "20"]);
    assert!(ok, "{err}");
    assert!(out.contains("max_ps_steps = 20    (this run: 20)"), "{out}"); // string-gap-exempt: the report aligns its columns
    let (ok, err) = render(&exe, &pdf, &[]);
    assert!(ok, "{err}");
    assert!(
        err.contains("the max_ps_steps limit (20) shaped this page"),
        "{err}"
    );

    let (ok, err) = render(&exe, &pdf, &["--max-ps-steps", "default"]);
    assert!(ok, "{err}");
    assert!(
        !err.contains("shaped this page"),
        "a flag outranks the file: {err}"
    );

    let (ok, out, err) = run(&exe, &["render-limits", "set", "render_limits", "off"]);
    assert!(ok, "{err}");
    assert!(out.starts_with("render_limits = off"), "{out}");
    let (ok, err) = render(&exe, &pdf, &[]);
    assert!(ok, "{err}");
    assert!(
        err.contains("max_ps_steps 20"),
        "a saved value still applies: {err}"
    );

    let (ok, _, err) = run(&exe, &["render-limits", "set", "max_bogus", "1"]);
    assert!(!ok);
    assert!(err.contains("is not a render limit"), "{err}");
    let (ok, _, err) = run(&exe, &["render-limits", "set", "max_page_content", "huge"]);
    assert!(!ok, "{err}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_saved_off_switch_lifts_every_limit_nobody_set() {
    let dir = scratch("saved_off");
    let exe = dir.join(Path::new(BIN).file_name().unwrap());
    std::fs::copy(BIN, &exe).unwrap();
    let pdf = write_pdf(&dir);

    let (ok, out, err) = run(&exe, &["render-limits", "set", "render_limits", "off"]);
    assert!(ok, "{err}");
    assert!(out.starts_with("render_limits = off"), "{out}");
    for key in pdfcer_settings::RENDER_LIMIT_KEYS {
        let line = format!("{key} = default    (this run: unlimited)"); // string-gap-exempt: the report aligns its columns
        assert!(out.contains(&line), "{key}: {out}");
    }
    let (ok, err) = render(&exe, &pdf, &[]);
    assert!(ok, "{err}");
    assert!(
        err.contains("render limits off; depth, nesting and cycle guards stay on"),
        "{err}"
    );

    let (ok, err) = render(&exe, &pdf, &["--max-ps-steps", "20"]);
    assert!(ok, "{err}");
    assert!(
        err.contains("the max_ps_steps limit (20) shaped this page"),
        "a flag outranks the saved switch: {err}"
    );
    let (ok, err) = render(&exe, &pdf, &["--max-coverage", "default"]);
    assert!(ok, "{err}");
    assert!(
        err.contains("render limits changed: max_ps_steps unlimited"),
        "a default flag restores that one cap: {err}"
    );
    assert!(!err.contains("max_coverage"), "{err}");
    std::fs::remove_dir_all(&dir).ok();
}
