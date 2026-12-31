//! Inside a knockout group a tiling-pattern fill knocks out what the group
//! painted earlier by the pattern's SHAPE, at the opacity the pattern cell
//! carries (ISO 32000-2 §11.4.6, §11.6.7): a translucent cell replaces the
//! earlier element where it has shape, and leaves it where it has none.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use crate::rgb_into_a_cmyk_group::build;
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderOptions, RenderedPage, render_page_with};

const A: [f32; 3] = [0.9, 0.6, 0.2];
const B: [f32; 3] = [0.2, 0.3, 0.8];
const C: [f32; 3] = [0.1, 0.8, 0.3];

fn stream(body: &str, dict: &str) -> String {
    format!(
        "<< {dict} /Length {} >>\nstream\n{body}\nendstream",
        body.len()
    )
}

/// Backdrop `A` on the page; in a group (`/K knockout`) a `B` rectangle,
/// then a `0 0 4 4` tiling cell whose `0 0 2 2` square is `C` at
/// `/ca .5` and whose rest is empty.
fn render(knockout: bool) -> RenderedPage {
    let rgb = |c: [f32; 3]| format!("{} {} {} rg", c[0], c[1], c[2]);
    let page = stream(&format!("{} 0 0 200 200 re f /K Do", rgb(A)), "");
    let group = format!("/Group << /S /Transparency /K {knockout} >>");
    let form = stream(
        &format!(
            "{} 10 10 180 180 re f /Pattern cs /P scn 0 0 200 200 re f",
            rgb(B)
        ),
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 200 200] {group} \
             /Resources << /Pattern << /P 6 0 R >> >>"
        ),
    );
    let cell = stream(
        &format!("/H gs {} 0 0 2 2 re f", rgb(C)),
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
         /BBox [0 0 4 4] /XStep 4 /YStep 4 \
         /Resources << /ExtGState << /H << /ca 0.5 >> >> >>",
    );
    let objs = [
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] \
             /Resources << /XObject << /K 5 0 R >> >> /Contents 4 0 R >>"
                .to_owned(),
        ),
        (4, page),
        (5, form),
        (6, cell),
    ];
    let objs: Vec<(u32, &str)> = objs.iter().map(|(n, s)| (*n, s.as_str())).collect();
    let doc = Document::from_bytes(build(&objs)).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    render_page_with(&doc, &p, 1.0, &RenderOptions::default()).expect("render")
}

fn px(page: &RenderedPage, x: u32, y: u32) -> [f32; 3] {
    let p = page.pixmap.pixel(x, y).expect("in bounds").demultiply();
    [p.red(), p.green(), p.blue()].map(|v| f32::from(v) / 255.0)
}

fn mix(top: [f32; 3], under: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| 0.5 * top[i] + 0.5 * under[i])
}

fn near(got: [f32; 3], want: [f32; 3], label: &str) {
    assert!(
        got.iter()
            .zip(want)
            .all(|(g, w)| (g - w).abs() <= 2.5 / 255.0),
        "{label}: got {got:?}, want {want:?}"
    );
}

/// Device pixel `(100, 102)` is inside a painted square of the cell
/// (page y 97..98); `(102, 102)` is in its empty half.
#[test]
fn a_translucent_cell_knocks_out_where_it_has_shape() {
    let page = render(true);
    near(
        px(&page, 100, 102),
        mix(C, A),
        "covered: C over the backdrop",
    );
    near(
        px(&page, 102, 102),
        B,
        "uncovered: the earlier element stays",
    );
    assert_eq!(
        page.diagnostics.transparency_groups_knockout_approximated,
        0
    );
}

#[test]
fn outside_a_knockout_group_the_cell_layers() {
    let page = render(false);
    near(px(&page, 100, 102), mix(C, B), "covered: C over B");
    near(px(&page, 102, 102), B, "uncovered");
}
