//! The raster choices as saved settings: each of `image_edges`,
//! `text_stroke_width`, `sub_pixel_fill`, `glyph_raster` and
//! `unregistered_group` saved in the settings file draws what its flag
//! draws, a flag overrides the saved
//! value, and an absent key draws what no settings file draws.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Tests fail loudly.

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

/// Smoothed edges: the CLI's default edge mode samples image edges and
/// glyph masks hard, where two of the four choices draw alike.
const SMOOTH: [&str; 2] = ["--edge-antialiasing", "on"];

/// A 200 x 100 pt page with one thing each choice draws differently: a
/// 0.3 pt tall image, text under a 0.3 pt outline, filled text, and two
/// filled squares smaller than a pixel.
fn write_pdf(dir: &Path) -> PathBuf {
    let content = "q 100 0 0 0.3 0 40.35 cm BI /W 1 /H 1 /CS /RGB /BPC 8 /F /AHx ID 334dcc> EI Q \
                   0.3 w BT /F1 14 Tf 2 Tr 10 60 Td (Bold bold) Tj ET \
                   BT /F1 12 Tf 0 Tr 10 80 Td (Hello hello hello) Tj ET \
                   0 0 0 rg 20.3 20.3 0.3 0.3 re f 150.2 20.6 0.4 0.4 re f \
                   /OC /U BDC 160 60 20 20 re f EMC";
    let objects = [
        // Group 5 is OFF but not listed in `/OCGs`, for `unregistered_group`.
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [] /D << /OFF [5 0 R] >> >> >>"
            .to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 100] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 \
         << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> \
         /Properties << /U 5 0 R >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /OCG /Name (Unlisted) >>".to_owned(),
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
    let path = dir.join("choices.pdf");
    std::fs::write(&path, pdf).unwrap();
    path
}

/// A scratch folder holding a private copy of the binary, so its portable
/// settings folder belongs to one test.
fn private_binary(tag: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "pdfcer_raster_choices_{tag}_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(Path::new(BIN).file_name().unwrap());
    std::fs::copy(BIN, &exe).unwrap();
    (dir, exe)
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

/// The PNG `verb` writes for `pdf` under `extra`, and the run's stderr.
fn raster(exe: &Path, verb: &str, pdf: &Path, extra: &[&str]) -> (Vec<u8>, String) {
    let png = pdf.with_extension("png");
    let mut args = vec![verb, pdf.to_str().unwrap(), "-o", png.to_str().unwrap()];
    args.extend_from_slice(&SMOOTH);
    args.extend_from_slice(extra);
    let (ok, _, err) = run(exe, &args);
    assert!(ok, "{verb} {extra:?}: {err}");
    (std::fs::read(&png).unwrap(), err)
}

fn save(exe: &Path, key: &str, value: &str) -> String {
    let (ok, out, err) = run(exe, &["raster-choices", "set", key, value]);
    assert!(ok, "set {key} {value}: {err}");
    out
}

/// Every key with its flag, its default value and the other values, as
/// the settings file spells them.
const CHOICES: [(&str, &str, &str, &[&str]); 5] = [
    ("image_edges", "--image-edges", "snapped", &["antialiased"]),
    (
        "text_stroke_width",
        "--text-stroke-width",
        "true_width",
        &["one_pixel_floor"],
    ),
    (
        "sub_pixel_fill",
        "--sub-pixel-fill",
        "touched",
        &["coverage"],
    ),
    ("glyph_raster", "--glyph-raster", "area", &["fast", "exact"]),
    (
        "unregistered_group",
        "--unregistered-group",
        "evaluate",
        &["ignore"],
    ),
];

#[test]
fn the_cli_flags_and_the_settings_file_name_the_same_choices() {
    let keys: Vec<&str> = CHOICES.iter().map(|c| c.0).collect();
    assert_eq!(keys, pdfcer_settings::RASTER_CHOICE_KEYS);
    for (key, _, default, others) in CHOICES {
        let mut all = vec![default];
        all.extend_from_slice(others);
        all.sort_unstable();
        let mut accepted = pdfcer_settings::raster_choice_values(key).unwrap().to_vec();
        accepted.sort_unstable();
        assert_eq!(all, accepted, "{key}");
    }
}

#[test]
fn a_saved_choice_draws_what_its_flag_draws_and_a_flag_overrides_it() {
    let (dir, exe) = private_binary("saved");
    let pdf = write_pdf(&dir);
    for verb in ["render-page", "export-image"] {
        let (plain, err) = raster(&exe, verb, &pdf, &[]);
        assert!(
            !err.contains("raster choices"),
            "defaults are silent: {err}"
        );
        for (key, flag, default, others) in CHOICES {
            let default_flag = default.replace('_', "-");
            for value in others {
                let flag_value = value.replace('_', "-");
                let (flagged, _) = raster(&exe, verb, &pdf, &[flag, &flag_value]);
                assert_ne!(
                    flagged, plain,
                    "{verb} {flag} {flag_value} changes the page"
                );

                let shown = save(&exe, key, value);
                assert!(
                    shown.contains(&format!("{key} = {value} "))
                        && shown.contains(&format!("(this run: {value};")),
                    "{shown}"
                );
                let (saved, err) = raster(&exe, verb, &pdf, &[]);
                assert!(
                    saved == flagged,
                    "{verb}: saved {key} = {value} draws as the flag does"
                );
                let note = format!("saved raster choices in force: {key} {value}");
                assert!(err.contains(&note), "{err}");

                let (overridden, err) = raster(&exe, verb, &pdf, &[flag, &default_flag]);
                assert!(
                    overridden == plain,
                    "{verb}: {flag} outranks the saved {key}"
                );
                assert!(
                    !err.contains("raster choices"),
                    "an overridden value is not in force: {err}"
                );

                save(&exe, key, "default");
                let (restored, err) = raster(&exe, verb, &pdf, &[]);
                assert!(
                    restored == plain,
                    "{verb}: {key} = default is the renderer's default"
                );
                assert!(!err.contains("raster choices"), "{err}");
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_absent_key_draws_what_no_settings_file_draws() {
    let (dir, exe) = private_binary("absent");
    let pdf = write_pdf(&dir);
    let before: Vec<Vec<u8>> = ["render-page", "export-image"]
        .map(|verb| raster(&exe, verb, &pdf, &[]).0)
        .into();

    let settings = pdfcer_settings::store_in(&dir.join("userdata"))
        .path
        .expect("a portable settings path");
    assert!(!settings.exists(), "no settings file before the first save");
    save(&exe, "image_edges", "default");
    let written = std::fs::read_to_string(&settings).unwrap();
    for key in pdfcer_settings::RASTER_CHOICE_KEYS {
        assert!(written.contains(&format!("\n{key} = default\n")), "{key}");
    }
    let stripped: String = written
        .lines()
        .filter(|line| {
            !pdfcer_settings::RASTER_CHOICE_KEYS
                .iter()
                .any(|key| line.starts_with(&format!("{key} =")))
        })
        .map(|line| format!("{line}\n"))
        .collect();
    assert_ne!(stripped, written);

    for text in [written, stripped] {
        std::fs::write(&settings, text).unwrap();
        for (verb, plain) in ["render-page", "export-image"].into_iter().zip(&before) {
            let (now, err) = raster(&exe, verb, &pdf, &[]);
            assert!(&now == plain, "{verb}: {err}");
            assert!(!err.contains("raster choices"), "{err}");
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_unknown_value_is_refused_by_key_with_the_values_it_takes() {
    let (dir, exe) = private_binary("unknown");
    let pdf = write_pdf(&dir);
    let (plain, _) = raster(&exe, "render-page", &pdf, &[]);

    let (ok, _, err) = run(&exe, &["raster-choices", "set", "sub_pixel_fill", "dither"]);
    assert!(!ok);
    assert!(
        err.contains("sub_pixel_fill does not take \"dither\": write default, touched, coverage"),
        "{err}"
    );
    let (ok, _, err) = run(&exe, &["raster-choices", "set", "edges", "snapped"]);
    assert!(!ok);
    assert!(err.contains("\"edges\" is not a raster choice"), "{err}");
    let (ok, _, err) = run(
        &exe,
        &[
            "render-page",
            pdf.to_str().unwrap(),
            "-o",
            "-",
            "--sub-pixel-fill",
            "dither",
        ],
    );
    assert!(!ok, "a mistyped flag is refused: {err}");

    // The same mistake typed into the file: named with its line, and the
    // page drawn under the default.
    save(&exe, "image_edges", "default");
    let settings = pdfcer_settings::store_in(&dir.join("userdata"))
        .path
        .expect("a portable settings path");
    let text = std::fs::read_to_string(&settings)
        .unwrap()
        .replace("sub_pixel_fill = default", "sub_pixel_fill = dither");
    std::fs::write(&settings, text).unwrap();
    let (now, err) = raster(&exe, "render-page", &pdf, &[]);
    assert!(now == plain, "{err}");
    assert!(
        err.contains("sub_pixel_fill") && err.contains("dither"),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn show_lists_every_choice_with_its_values() {
    let (dir, exe) = private_binary("show");
    let (ok, out, err) = run(&exe, &["raster-choices"]);
    assert!(ok, "{err}");
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        [
            "image_edges = default    (this run: snapped; values: snapped, antialiased)", // string-gap-exempt: the report aligns its columns
            "text_stroke_width = default    (this run: true_width; values: true_width, one_pixel_floor)", // string-gap-exempt: the report aligns its columns
            "sub_pixel_fill = default    (this run: touched; values: touched, coverage)", // string-gap-exempt: the report aligns its columns
            "glyph_raster = default    (this run: area; values: fast, area, exact)", // string-gap-exempt: the report aligns its columns
            "unregistered_group = default    (this run: evaluate; values: evaluate, ignore)", // string-gap-exempt: the report aligns its columns
        ]
    );
    std::fs::remove_dir_all(&dir).ok();
}
