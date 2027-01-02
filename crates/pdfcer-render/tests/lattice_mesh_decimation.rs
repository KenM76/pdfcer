//! A type 5 lattice past the vertex or triangle ceiling is decimated evenly, so the
//! whole lattice is drawn coarser and the coarsening is noted, rather than
//! painting only its first rows (ISO 32000-2 §8.7.4.5.6, `MSH21`/`MSH22`).

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderLimits, RenderOptions, RenderedPage};

const K: u32 = 1500;
const M: u32 = 1000;

/// `M` rows of `K` vertices over the 100 x 100 page; 16-bit coordinates,
/// 8-bit grey from white on the first row to black on the last.
fn lattice() -> Vec<u8> {
    let mut out = Vec::with_capacity((K * M * 5) as usize);
    for i in 0..M {
        for j in 0..K {
            #[allow(clippy::cast_possible_truncation)]
            let (x, y) = ((j * 65535 / (K - 1)) as u16, (i * 65535 / (M - 1)) as u16);
            out.extend_from_slice(&x.to_be_bytes());
            out.extend_from_slice(&y.to_be_bytes());
            #[allow(clippy::cast_possible_truncation)]
            out.push((255 - i * 255 / (M - 1)) as u8);
        }
    }
    out
}

fn pdf(mesh: &[u8]) -> Vec<u8> {
    let content = "/Sh0 sh";
    let mut shading = format!(
        "<< /ShadingType 5 /ColorSpace /DeviceGray /BitsPerCoordinate 16 \
         /BitsPerComponent 8 /VerticesPerRow {K} \
         /Decode [0 100 0 100 0 1] /Length {} >>\nstream\n",
        mesh.len()
    )
    .into_bytes();
    shading.extend_from_slice(mesh);
    shading.extend_from_slice(b"\nendstream");
    let objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
           /Resources << /Shading << /Sh0 5 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        )
        .into_bytes(),
        shading,
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

/// The lattice rendered at scale 1 under `limits`.
fn render(limits: RenderLimits) -> RenderedPage {
    render_with(RenderOptions::default().with_render_limits(limits))
}

fn render_with(options: RenderOptions) -> RenderedPage {
    let doc = Document::from_bytes(pdf(&lattice())).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    pdfcer_render::render_page_with(&doc, &pages[0], 1.0, &options).expect("renders")
}

#[test]
fn a_lattice_past_the_vertex_ceiling_is_drawn_whole_and_noted() {
    // 1 500 000 vertices, past a 1 000 000 ceiling: cut off, only the
    // first two thirds of the rows would paint.
    let p = render(RenderLimits::default().with_max_mesh_records(Some(1_000_000)));
    let grey = |y: u32| p.pixmap.pixel(50, 100 - y).expect("on the page").red();
    assert!(grey(10) > 205, "the first rows paint light: {}", grey(10));
    assert!(
        (110..150).contains(&grey(50)),
        "the middle row is mid-grey: {}",
        grey(50)
    );
    assert!(
        grey(95) < 30,
        "the last rows paint dark, not blank: {}",
        grey(95)
    );
    let notes = &p.diagnostics.shading.notes;
    assert!(
        notes
            .iter()
            .any(|n| n.contains("past the vertex or triangle ceiling")),
        "the coarsening is disclosed: {notes:?}"
    );
    assert_eq!(p.diagnostics.shading.mesh_truncated, 0, "{notes:?}");
}

#[test]
fn a_lattice_within_the_memory_share_draws_whole_under_the_defaults() {
    let p = render(RenderLimits::default());
    let notes = &p.diagnostics.shading.notes;
    assert!(
        !notes
            .iter()
            .any(|n| n.contains("triangle ceiling") || n.contains("memory budget")),
        "1 500 000 vertices fit: {notes:?}"
    );
    assert!(p.diagnostics.all_limits_reached().is_empty(), "{notes:?}");
    let grey = |y: u32| p.pixmap.pixel(50, 100 - y).expect("on the page").red();
    assert!(grey(95) < 30, "the last rows paint: {}", grey(95));
}

#[test]
fn a_lattice_past_its_memory_share_is_thinned_and_noted_without_a_limit() {
    let mut options = RenderOptions::default();
    options.decode_limits = pdfcer_image_codec::peak::DecodeLimits::new(64 << 20);
    let p = render_with(options);
    let notes = &p.diagnostics.shading.notes;
    assert!(
        notes
            .iter()
            .any(|n| n.contains("past the vertex or triangle ceiling")),
        "a quarter of 64 MiB holds fewer than 1 500 000 vertices: {notes:?}"
    );
    assert!(
        p.diagnostics.all_limits_reached().is_empty(),
        "no limit bound: {notes:?}"
    );
    let grey = |y: u32| p.pixmap.pixel(50, 100 - y).expect("on the page").red();
    assert!(grey(95) < 30, "the whole lattice is drawn: {}", grey(95));
}
