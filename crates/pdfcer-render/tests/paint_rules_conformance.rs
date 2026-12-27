//! Paint rules the standard states exactly, each pinned by a synthetic page
//! whose centre pixel colour can only come out right one way.
//!
//! - `/BM` as an array: the first recognised mode wins (ISO 32000-1 §11.6.3).
//! - A shading pattern's `/Background` fills the area first (§8.7.4.3 Table 78).
//! - A degenerate subpath strokes as a disc under round caps and as nothing
//!   under butt or projecting-square caps (§8.5.3.2).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;

fn build(objects: &[(u32, &str)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets: Vec<(u32, usize)> = Vec::new();
    for (num, body) in objects {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    let max_num = objects.iter().map(|(n, _)| *n).max().unwrap_or(0);
    buf.extend_from_slice(format!("xref\n0 {}\n", max_num + 1).as_bytes());
    buf.extend_from_slice(b"0000000000 65535 f \n");
    for num in 1..=max_num {
        match offsets.iter().find(|(n, _)| *n == num) {
            Some((_, off)) => buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes()),
            None => buf.extend_from_slice(b"0000000000 65535 f \n"),
        }
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            max_num + 1
        )
        .as_bytes(),
    );
    buf
}

/// Render a 100 x 100 pt page with `resources` and `content` at 1 px/pt and
/// return the RGB of device pixel (`x`, `y`), y down.
fn pixel(resources: &str, content: &str, x: u32, y: u32) -> [u8; 3] {
    let stream = format!("{content}\n");
    let bytes = build(&[
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>",
        ),
        (
            3,
            &format!(
                "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << {resources} >> >>"
            ),
        ),
        (
            4,
            &format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
        ),
    ]);
    let doc = Document::from_bytes(bytes).expect("parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    let page = pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders");
    let px = page.pixmap.pixel(x, y).expect("pixel");
    [px.red(), px.green(), px.blue()]
}

fn near(got: [u8; 3], want: [u8; 3]) -> bool {
    got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 3)
}

#[test]
fn a_blend_mode_array_uses_its_first_recognised_entry() {
    // Backdrop 0.5 grey, source 0.5 grey: Multiply gives 0.25, Normal 0.5.
    let res = "/ExtGState << /U << /BM [/NoSuchMode /Multiply] >> \
               /K << /BM [/NoSuchMode /AlsoUnknown] >> >>";
    let body = |gs: &str| format!("0.5 g 0 0 100 100 re f /{gs} gs 0.5 g 0 0 100 100 re f");
    let multiply = pixel(res, &body("U"), 50, 50);
    assert!(
        near(multiply, [64, 64, 64]),
        "first recognised is Multiply: {multiply:?}"
    );
    let normal = pixel(res, &body("K"), 50, 50);
    assert!(
        near(normal, [128, 128, 128]),
        "none recognised is Normal: {normal:?}"
    );
}

#[test]
fn a_shading_pattern_paints_its_background_outside_the_shading() {
    // An axial shading over x 0..10 without /Extend leaves x > 10 to
    // /Background, which is pure blue.
    let res = "/Pattern << /P << /PatternType 2 /Shading << /ShadingType 2 \
               /ColorSpace /DeviceRGB /Coords [0 0 10 0] /Background [0 0 1] \
               /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 1 0] /N 1 >> \
               >> >> >>";
    let got = pixel(
        res,
        "1 1 1 rg 0 0 100 100 re f /Pattern cs /P scn 0 0 100 100 re f",
        50,
        50,
    );
    assert!(
        near(got, [0, 0, 255]),
        "the background fills the area: {got:?}"
    );
    // `sh` ignores /Background (Table 78), so the page stays white there.
    let sh_res = "/Shading << /S << /ShadingType 2 /ColorSpace /DeviceRGB \
                  /Coords [0 0 10 0] /Background [0 0 1] \
                  /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 1 0] /N 1 >> >> >>";
    let got = pixel(sh_res, "/S sh", 50, 50);
    assert!(
        near(got, [255, 255, 255]),
        "sh ignores the background: {got:?}"
    );
}

#[test]
fn a_degenerate_subpath_strokes_only_under_round_caps() {
    // Width 40 at (50, 50): a round cap paints a disc reaching the centre.
    for (cap, want) in [(1, [0, 0, 0]), (0, [255, 255, 255]), (2, [255, 255, 255])] {
        for path in [
            "50 50 m h",
            "50 50 m 50 50 l",
            "50 50 m h 50 50 m 50 50 l h",
        ] {
            let got = pixel("", &format!("40 w {cap} J 0 G {path} S"), 50, 50);
            assert!(near(got, want), "cap {cap}, `{path}`: {got:?}");
        }
    }
    // A trailing lone `m` paints nothing whatever the cap.
    let got = pixel("", "40 w 1 J 0 G 50 50 m S", 50, 50);
    assert!(near(got, [255, 255, 255]), "a lone m: {got:?}");
    // The rule is about zero-length SUBPATHS: a real segment beside one
    // still strokes under a butt cap.
    let got = pixel("", "40 w 0 J 0 G 50 50 m h 10 50 m 90 50 l S", 50, 50);
    assert!(
        near(got, [0, 0, 0]),
        "a real segment still strokes: {got:?}"
    );
}
