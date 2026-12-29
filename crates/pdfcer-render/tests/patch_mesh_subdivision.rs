//! A patch mesh is subdivided per parametric direction, so a mesh of many
//! sliver patches is drawn to its last patch rather than spending the
//! triangle ceiling on cells finer than a pixel across (ISO 32000-2
//! §8.7.4.5.6; MSH33: a later patch paints over an earlier one).

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::RenderedPage;

/// One flag-0 type 6 patch over the box `(x0, y0)`-`(x1, y1)` with straight
/// edges, in one RGB colour; 16-bit coordinates over `/Decode [0 400 ...]`.
fn patch(out: &mut Vec<u8>, [x0, y0, x1, y1]: [f64; 4], rgb: [u8; 3]) {
    let (w, h) = (x1 - x0, y1 - y0);
    let ring = [
        (x0, y0),
        (x0, y0 + h / 3.0),
        (x0, y0 + 2.0 * h / 3.0),
        (x0, y1),
        (x0 + w / 3.0, y1),
        (x0 + 2.0 * w / 3.0, y1),
        (x1, y1),
        (x1, y1 - h / 3.0),
        (x1, y1 - 2.0 * h / 3.0),
        (x1, y0),
        (x1 - w / 3.0, y0),
        (x1 - 2.0 * w / 3.0, y0),
    ];
    out.push(0);
    for (x, y) in ring {
        for v in [x, y] {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let q = (v / 400.0 * 65535.0).round() as u16;
            out.extend_from_slice(&q.to_be_bytes());
        }
    }
    for _ in 0..4 {
        out.extend_from_slice(&rgb);
    }
}

fn pdf(mesh: &[u8]) -> Vec<u8> {
    let content = "/Sh0 sh";
    let mut shading = format!(
        "<< /ShadingType 6 /ColorSpace /DeviceRGB /BitsPerCoordinate 16 \
         /BitsPerComponent 8 /BitsPerFlag 8 \
         /Decode [0 400 0 400 0 1 0 1 0 1] /Length {} >>\nstream\n",
        mesh.len()
    )
    .into_bytes();
    shading.extend_from_slice(mesh);
    shading.extend_from_slice(b"\nendstream");
    let objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] \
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

fn rgb(p: &RenderedPage, x: u32, y: u32) -> (u8, u8, u8) {
    let px = p.pixmap.pixel(x, 400 - y).expect("on the page");
    (px.red(), px.green(), px.blue())
}

#[test]
fn a_mesh_of_sliver_patches_is_drawn_to_its_last_patch() {
    // 600 patches 0.5 x 300 px, then one 200 x 200 cyan patch on top. Cut
    // as finely across as along, the slivers alone ask 600 x 8192
    // triangles, past the 4 000 000 ceiling.
    let mut mesh = Vec::new();
    for i in 0..600 {
        let x = 50.0 + 0.5 * f64::from(i);
        patch(&mut mesh, [x, 50.0, x + 0.5, 350.0], [255, 128, 0]);
    }
    patch(&mut mesh, [100.0, 100.0, 300.0, 300.0], [0, 255, 255]);
    let doc = Document::from_bytes(pdf(&mesh)).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    let p = pdfcer_render::render_page(&doc, &pages[0], 1.0).expect("renders");
    assert_eq!(rgb(&p, 200, 200), (0, 255, 255), "the last patch paints");
    assert_eq!(rgb(&p, 330, 330), (255, 128, 0), "every sliver paints");
    assert_eq!(p.diagnostics.content_truncated, 0);
    assert_eq!(p.diagnostics.content_approximated, 0);
}
