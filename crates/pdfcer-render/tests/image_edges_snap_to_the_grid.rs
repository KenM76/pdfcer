//! `ImageEdges::Snapped` rounds an unrotated image's edges to the pixel
//! grid, so a stack of abutting images thinner than a pixel paints solid
//! instead of washing out by compounded edge coverage (ISO 32000-2
//! §10.6.4: a pixel an image touches is painted); `Antialiased` keeps
//! edge coverage. Colour images and stencil masks behave alike.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use crate::rgb_into_a_cmyk_group::build;
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{ImageEdges, RenderOptions, RenderedPage, render_page_with};

/// The colour every strip paints, as the device `u8` it renders to.
const BLUE: [u8; 3] = [51, 77, 204];

/// 200 strips, each `0.05` pt tall, abutting over page y 50..60, drawn with
/// `/I Do` under `matrix` (`{y}` is the strip's bottom) on an orange page.
fn page(image: &str, paint: &str, matrix: &str) -> Vec<u8> {
    let strips: String = (0..200)
        .map(|i| {
            let y = 50.0 + f64::from(i) * 0.05;
            format!(
                "q {} cm /I Do Q\n",
                matrix.replace("{y}", &format!("{y:.2}"))
            )
        })
        .collect();
    let body = format!("0.9 0.6 0.2 rg 0 0 200 200 re f {paint}\n{strips}");
    let content = format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len());
    let objs = [
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_owned()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned()),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] \
             /Resources << /XObject << /I 5 0 R >> >> /Contents 4 0 R >>"
                .to_owned(),
        ),
        (4, content),
        (5, image.to_owned()),
    ];
    let objs: Vec<(u32, &str)> = objs.iter().map(|(n, s)| (*n, s.as_str())).collect();
    build(&objs)
}

const RGB: &str = "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 \
    /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode \
    /Length 7 >>\nstream\n334dcc>\nendstream";
const STENCIL: &str = "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 \
    /ImageMask true /BitsPerComponent 1 /Decode [1 0] /Filter /ASCIIHexDecode \
    /Length 3 >>\nstream\nff>\nendstream";
const FLAT: &str = "160 0 0 0.05 20 {y}";

fn render(bytes: Vec<u8>, edges: ImageEdges) -> RenderedPage {
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    let opts = RenderOptions::default().with_image_edges(edges);
    render_page_with(&doc, &p, 1.0, &opts).expect("render")
}

/// Device rows 141..149 lie wholly inside the strips (page y 51..59).
fn band(page: &RenderedPage) -> Vec<[u8; 3]> {
    (141..149)
        .flat_map(|y| (30..170).map(move |x| (x, y)))
        .map(|(x, y)| {
            let p = page.pixmap.pixel(x, y).expect("in bounds").demultiply();
            [p.red(), p.green(), p.blue()]
        })
        .collect()
}

#[test]
fn abutting_sub_pixel_images_paint_solid_when_snapped() {
    for (image, paint) in [(RGB, ""), (STENCIL, "0.2 0.3 0.8 rg")] {
        let snapped = band(&render(page(image, paint, FLAT), ImageEdges::Snapped));
        assert!(
            snapped.iter().all(|&c| c == BLUE),
            "snapped: {:?}",
            snapped[0]
        );
        let aa = band(&render(page(image, paint, FLAT), ImageEdges::Antialiased));
        assert!(
            aa.iter().all(|c| c[0] > BLUE[0] + 30),
            "antialiased washes out: {:?}",
            aa[0]
        );
    }
}

#[test]
fn the_default_is_snapped() {
    let bytes = || page(RGB, "", FLAT);
    let default = RenderOptions::default();
    let doc = Document::from_bytes(bytes()).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    let by_default = render_page_with(&doc, &p, 1.0, &default).expect("render");
    let snapped = render(bytes(), ImageEdges::Snapped);
    assert_eq!(by_default.pixmap.data(), snapped.pixmap.data());
}

#[test]
fn a_rotated_image_is_antialiased_either_way() {
    let skewed = "160 1 0 0.05 20 {y}";
    let a = render(page(RGB, "", skewed), ImageEdges::Snapped);
    let b = render(page(RGB, "", skewed), ImageEdges::Antialiased);
    assert_eq!(a.pixmap.data(), b.pixmap.data());
}
