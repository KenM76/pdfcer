//! `pdfcer set-crop-box` and `set-page-size --crop` (`G056`): the page
//! grows visibly when its crop box equalled its sheet.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{self, Rect};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

fn build_pdf(bodies: &[&str]) -> Vec<u8> {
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
    buf
}

/// One page whose crop box equals its sheet — the Word/Acrobat shape.
fn word_shaped(dir: &Path) -> PathBuf {
    let path = dir.join("in.pdf");
    std::fs::write(
        &path,
        build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] \
             /CropBox [0 0 300 300] /Resources << >> >>",
        ]),
    )
    .unwrap();
    path
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcer-set-crop-box-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

fn crop_of(path: &Path) -> Rect {
    let doc = Document::from_bytes(std::fs::read(path).unwrap()).unwrap();
    page_tree::pages(&doc).unwrap()[0].crop_box
}

#[test]
fn set_page_size_grows_the_visible_page_by_default() {
    let dir = tmp("grow");
    let input = word_shaped(&dir);
    let out = dir.join("out.pdf");
    let o = run(&[
        "set-page-size",
        input.to_str().unwrap(),
        "--width",
        "600",
        "--height",
        "600",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(
        stdout
            .trim_end()
            .ends_with("crop_followed=1 boxes_outside=0"),
        "{stdout}"
    );
    assert_eq!(crop_of(&out), Rect::from_corners(0.0, 0.0, 600.0, 600.0));
}

#[test]
fn set_page_size_crop_keep_is_the_old_behaviour() {
    let dir = tmp("keep");
    let input = word_shaped(&dir);
    let out = dir.join("out.pdf");
    let o = run(&[
        "set-page-size",
        input.to_str().unwrap(),
        "--width",
        "600",
        "--height",
        "600",
        "--crop",
        "keep",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(crop_of(&out), Rect::from_corners(0.0, 0.0, 300.0, 300.0));
}

#[test]
fn set_crop_box_sets_and_resets() {
    let dir = tmp("set-reset");
    let input = word_shaped(&dir);
    let cropped = dir.join("cropped.pdf");
    let o = run(&[
        "set-crop-box",
        input.to_str().unwrap(),
        "--rect",
        "10,20,110,220",
        "-o",
        cropped.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("explicit=1"));
    assert_eq!(
        crop_of(&cropped),
        Rect::from_corners(10.0, 20.0, 110.0, 220.0)
    );

    let reset = dir.join("reset.pdf");
    let o = run(&[
        "set-crop-box",
        cropped.to_str().unwrap(),
        "--reset",
        "-o",
        reset.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("removed=1"));
    assert_eq!(crop_of(&reset), Rect::from_corners(0.0, 0.0, 300.0, 300.0));
}

#[test]
fn set_crop_box_refuses_a_rectangle_off_the_sheet() {
    let dir = tmp("refuse");
    let input = word_shaped(&dir);
    let out = dir.join("out.pdf");
    let o = run(&[
        "set-crop-box",
        input.to_str().unwrap(),
        "--rect",
        "400,400,500,500",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("leaves nothing visible"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn set_page_size_notes_a_bleed_box_left_off_the_sheet() {
    let dir = tmp("bleed");
    let input = dir.join("in.pdf");
    std::fs::write(
        &input,
        build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1100 1100] \
             /BleedBox [10 10 1000 1000] /Resources << >> >>",
        ]),
    )
    .unwrap();
    let out = dir.join("out.pdf");
    let o = run(&[
        "set-page-size",
        input.to_str().unwrap(),
        "--width",
        "595",
        "--height",
        "842",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(stdout.trim_end().ends_with("boxes_outside=1"), "{stdout}");
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert!(
        stderr.contains("/BleedBox [10.0000 10.0000 1000.0000 1000.0000] is no longer inside"),
        "{stderr}"
    );
}

/// A 300x300 page painting one black square at [100 150 150 210], under
/// `/Rotate rotate`.
fn inked(dir: &Path, rotate: u16) -> PathBuf {
    let path = dir.join(format!("inked-{rotate}.pdf"));
    let content = "0 0 0 rg 100 150 50 60 re f";
    std::fs::write(
        &path,
        build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Rotate {rotate} \
                 /Resources << >> /Contents 4 0 R >>"
            ),
            &format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        ]),
    )
    .unwrap();
    path
}

#[test]
fn remove_white_margins_fits_the_crop_to_the_ink_at_every_rotation() {
    let dir = tmp("white-margins");
    for rotate in [0_u16, 90, 180, 270] {
        let input = inked(&dir, rotate);
        let out = dir.join(format!("fitted-{rotate}.pdf"));
        let o = run(&[
            "set-crop-box",
            input.to_str().unwrap(),
            "--remove-white-margins",
            "--margin",
            "5",
            "-o",
            out.to_str().unwrap(),
        ]);
        let stderr = String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{stderr}");
        assert!(stderr.contains("content found within"), "{stderr}");
        assert!(String::from_utf8_lossy(&o.stdout).contains("detected=1 blank=0"));
        let c = crop_of(&out);
        let want = [95.0, 145.0, 155.0, 215.0];
        let got = [c.llx, c.lly, c.urx, c.ury];
        for (g, w) in got.iter().zip(want) {
            // One pixel of padding at 2 px/pt, plus antialiasing.
            assert!((g - w).abs() <= 1.0, "rotate {rotate}: {got:?} vs {want:?}");
        }
    }
}

#[test]
fn a_blank_page_keeps_its_box_and_says_so() {
    let dir = tmp("blank");
    let input = word_shaped(&dir);
    let out = dir.join("out.pdf");
    let o = run(&[
        "set-crop-box",
        input.to_str().unwrap(),
        "--remove-white-margins",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("nothing painted"));
    assert!(String::from_utf8_lossy(&o.stdout).contains("changed=0"));
}

#[test]
fn box_and_parity_select_the_trim_box_on_odd_pages() {
    let dir = tmp("trim-odd");
    let input = dir.join("three.pdf");
    let page = "<< /Type /Page /Parent 2 0 R /Resources << >> >>";
    std::fs::write(
        &input,
        build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 300 300] >>",
            page,
            page,
            page,
        ]),
    )
    .unwrap();
    let out = dir.join("out.pdf");
    let o = run(&[
        "set-crop-box",
        input.to_str().unwrap(),
        "--pages",
        "all",
        "--odd",
        "--box",
        "trim",
        "--rect",
        "9,9,291,291",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(stdout.contains("pages_set=2 explicit=2"), "{stdout}");
    assert!(stdout.contains("box=trim"), "{stdout}");
    let bytes = std::fs::read(&out).unwrap();
    let hits = bytes.windows(9).filter(|w| w == b"/TrimBox ").count()
        + bytes.windows(9).filter(|w| w == b"/TrimBox[").count();
    assert_eq!(hits, 2, "two pages carry a trim box");
    assert_eq!(crop_of(&out), Rect::from_corners(0.0, 0.0, 300.0, 300.0));
}

#[test]
fn margin_needs_remove_white_margins_and_rect_conflicts_with_it() {
    let dir = tmp("conflicts");
    let input = word_shaped(&dir);
    let out = dir.join("out.pdf");
    let (i, o) = (input.to_str().unwrap(), out.to_str().unwrap());
    let r = run(&[
        "set-crop-box",
        i,
        "--rect",
        "1,1,9,9",
        "--margin",
        "3",
        "-o",
        o,
    ]);
    assert!(!r.status.success());
    let r = run(&[
        "set-crop-box",
        i,
        "--rect",
        "1,1,9,9",
        "--remove-white-margins",
        "-o",
        o,
    ]);
    assert!(!r.status.success());
}
