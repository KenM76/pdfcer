//! Small type 4, 5, 6 and 7 mesh shadings (ISO 32000-1 §8.7.4.5.5–8) in
//! spaces that convert per vertex, split per cell, carry ink and read a
//! parametric `t`, each rendered to a pinned pixel hash; and overlapping
//! triangles painting in stream order.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;

/// The colour space of a case: its `/ColorSpace` and `/Function` entries,
/// its `/Decode` colour ranges and the component values of colour `i`.
#[derive(Clone, Copy, Debug)]
enum Space {
    Rgb,
    Cmyk,
    CalRgb,
    Parametric,
}

impl Space {
    const ALL: [Self; 4] = [Self::Rgb, Self::Cmyk, Self::CalRgb, Self::Parametric];

    fn entries(self) -> &'static str {
        match self {
            Self::Rgb => "/ColorSpace /DeviceRGB",
            Self::Cmyk => "/ColorSpace /DeviceCMYK",
            Self::CalRgb => {
                "/ColorSpace [/CalRGB << /WhitePoint [0.9505 1 1.089] /Gamma [2.2 2.2 2.2] >>]"
            }
            Self::Parametric => {
                "/ColorSpace /DeviceRGB /Function << /FunctionType 2 /Domain [0 1] \
                 /C0 [1 0.2 0] /C1 [0 0.3 1] /N 1 >>"
            }
        }
    }

    fn ncomp(self) -> usize {
        match self {
            Self::Rgb | Self::CalRgb => 3,
            Self::Cmyk => 4,
            Self::Parametric => 1,
        }
    }

    /// Eight-bit components of the `i`-th colour, a spread of hues.
    fn colour(self, i: usize) -> Vec<u8> {
        let n = self.ncomp();
        #[allow(clippy::cast_possible_truncation)]
        (0..n)
            .map(|c| ((i * 97 + c * 61 + 13) % 256) as u8)
            .collect()
    }
}

/// A record writer: 8-bit flags, 16-bit coordinates over `[0, 100]`,
/// 8-bit colour components.
#[derive(Default)]
struct Stream(Vec<u8>);

impl Stream {
    fn flag(&mut self, f: u8) {
        self.0.push(f);
    }

    fn point(&mut self, x: f32, y: f32) {
        for v in [x, y] {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let q = (v / 100.0 * 65535.0).round().clamp(0.0, 65535.0) as u16;
            self.0.extend_from_slice(&q.to_be_bytes());
        }
    }

    fn colour(&mut self, space: Space, i: usize) {
        self.0.extend(space.colour(i));
    }
}

/// Type 4: a fan of triangles continued by flags 1 and 2, overlapping.
fn type4(space: Space) -> Vec<u8> {
    let mut s = Stream::default();
    let pts = [
        (10.0, 10.0),
        (90.0, 20.0),
        (40.0, 90.0),
        (80.0, 80.0),
        (5.0, 60.0),
        (60.0, 5.0),
    ];
    for (i, &(x, y)) in pts.iter().enumerate() {
        s.flag(match i {
            0..=2 => 0,
            3 | 5 => 1,
            _ => 2,
        });
        s.point(x, y);
        s.colour(space, i);
    }
    s.0
}

/// Type 5: six rows of seven vertices whose middle columns fold back.
fn type5(space: Space) -> Vec<u8> {
    let mut s = Stream::default();
    let xs = [5.0, 30.0, 60.0, 40.0, 20.0, 55.0, 95.0];
    for row in 0..6 {
        for (col, &x) in xs.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 5.0 + row as f32 * 18.0 + col as f32 * 0.7;
            s.point(x, y);
            s.colour(space, row * 7 + col);
        }
    }
    s.0
}

/// Twelve boundary points of a curved patch over `(x0, y0)`..`(x0+w, y0+h)`
/// in `MSH26`'s order, bulged so the patch folds slightly.
fn boundary(x0: f32, y0: f32, w: f32, h: f32) -> Vec<(f32, f32)> {
    let p = |u: f32, v: f32| (x0 + u * w, y0 + v * h);
    vec![
        p(0.0, 0.0),
        p(-0.1, 0.33),
        p(0.2, 0.66),
        p(0.0, 1.0),
        p(0.33, 1.2),
        p(0.66, 0.8),
        p(1.0, 1.0),
        p(1.1, 0.66),
        p(0.7, 0.33),
        p(1.0, 0.0),
        p(0.66, -0.1),
        p(0.33, 0.2),
    ]
}

/// Types 6 and 7: a patch, then one continued from its `D` side (flag 2)
/// that overlaps it.
fn patches(space: Space, tensor: bool) -> Vec<u8> {
    let mut s = Stream::default();
    let inner = |x0: f32, y0: f32| {
        [
            (x0 + 15.0, y0 + 15.0),
            (x0 + 15.0, y0 + 30.0),
            (x0 + 30.0, y0 + 30.0),
            (x0 + 30.0, y0 + 15.0),
        ]
    };
    s.flag(0);
    for (x, y) in boundary(10.0, 10.0, 45.0, 45.0) {
        s.point(x, y);
    }
    if tensor {
        for (x, y) in inner(10.0, 10.0) {
            s.point(x, y);
        }
    }
    for i in 0..4 {
        s.colour(space, i);
    }
    s.flag(2);
    for (x, y) in boundary(35.0, 40.0, 50.0, 50.0).into_iter().skip(4) {
        s.point(x, y);
    }
    if tensor {
        for (x, y) in inner(40.0, 40.0) {
            s.point(x, y);
        }
    }
    for i in 4..6 {
        s.colour(space, i);
    }
    s.0
}

/// A one-page file painting the mesh `data` of `shading_type` over the
/// 100 x 100 page; a lattice has `k` vertices per row.
fn pdf(shading_type: u8, space: Space, k: u32, data: &[u8]) -> Vec<u8> {
    let ranges = vec!["0 1"; space.ncomp()].join(" ");
    let mut dict = format!(
        "/ShadingType {shading_type} {} /BitsPerCoordinate 16 /BitsPerComponent 8 \
         /Decode [0 100 0 100 {ranges}] /Length {}",
        space.entries(),
        data.len()
    );
    if shading_type == 5 {
        dict.push_str(&format!(" /VerticesPerRow {k}"));
    } else {
        dict.push_str(" /BitsPerFlag 8");
    }
    let content = b"/Sh0 sh\n";
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    let mut obj = |out: &mut Vec<u8>, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    obj(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    obj(&mut out, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    obj(
        &mut out,
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
          /Resources << /Shading << /Sh0 5 0 R >> >> /Contents 4 0 R >>",
    );
    let mut page = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    page.extend_from_slice(content);
    page.extend_from_slice(b"\nendstream");
    obj(&mut out, &page);
    let mut sh = format!("<< {dict} >>\nstream\n").into_bytes();
    sh.extend_from_slice(data);
    sh.extend_from_slice(b"\nendstream");
    obj(&mut out, &sh);
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn render(bytes: Vec<u8>) -> pdfcer_render::RenderedPage {
    let doc = Document::from_bytes(bytes).expect("synthetic file parses");
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    pdfcer_render::render_page(&doc, &page, 1.5).expect("renders")
}

/// FNV-1a over the page's pixels.
fn hash(p: &pdfcer_render::RenderedPage) -> u64 {
    p.pixmap.data().iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Pixel hashes per `(type, space)`, in [`Space::ALL`]'s order.
const EXPECTED: [(u8, [u64; 4]); 4] = [
    (
        4,
        [
            0xe2ff_81bf_1804_0ac8,
            0xf543_8d3f_bf61_7498,
            0x01d6_b2b0_b7cb_6e06,
            0x00e5_c489_9d5c_3bab,
        ],
    ),
    (
        5,
        [
            0xaa88_cc98_cf77_b9db,
            0x85d7_82e1_b6fe_2043,
            0x3b1a_85ec_3ee8_d754,
            0xadf4_bb1b_3ee2_a4c6,
        ],
    ),
    (
        6,
        [
            0x7d8f_ed5b_f3bd_5447,
            0xc993_f2b6_3db8_ade9,
            0xd9e2_e9da_eb0a_eef8,
            0x49e0_ce06_1a20_9d6d,
        ],
    ),
    (
        7,
        [
            0xbe88_ea61_9d02_d521,
            0x57af_426c_6edc_7aa9,
            0xc14f_92db_8998_fd58,
            0x323f_00ae_0bbf_428b,
        ],
    ),
];

#[test]
fn every_mesh_type_paints_its_pinned_pixels() {
    let mut got = Vec::new();
    for (ty, _) in EXPECTED {
        let mut row = [0u64; 4];
        for (slot, space) in row.iter_mut().zip(Space::ALL) {
            let data = match ty {
                4 => type4(space),
                5 => type5(space),
                _ => patches(space, ty == 7),
            };
            let p = render(pdf(ty, space, 7, &data));
            let notes = &p.diagnostics.shading.notes;
            assert_eq!(
                p.diagnostics.shading.mesh_unusable, 0,
                "type {ty} {space:?}: {notes:?}"
            );
            assert_eq!(
                p.diagnostics.shading.mesh_truncated, 0,
                "type {ty} {space:?}: {notes:?}"
            );
            let painted = p
                .pixmap
                .pixels()
                .iter()
                .filter(|c| c.red() != 255 || c.green() != 255 || c.blue() != 255)
                .count();
            assert!(painted > 2000, "type {ty} {space:?} paints: {painted}");
            *slot = hash(&p);
        }
        got.push((ty, row));
    }
    assert_eq!(got, EXPECTED, "pixel hashes changed: {got:#x?}");
}

/// Where a lattice folds back, the later cell paints over the earlier one
/// (`MSH22`'s cell order).
#[test]
fn a_folded_lattice_paints_its_later_cell_on_top() {
    // One row pair: columns at x = 10, 90, 10. Columns 0 and 1 are red,
    // column 2 blue, so the second cell covers the first near x = 10 with
    // mostly blue.
    let mut s = Stream::default();
    for y in [20.0, 80.0] {
        for (x, c) in [
            (10.0, [255, 0, 0]),
            (90.0, [255, 0, 0]),
            (10.0, [0, 0, 255]),
        ] {
            s.point(x, y);
            s.0.extend(c);
        }
    }
    let p = render(pdf(5, Space::Rgb, 3, &s.0));
    let px = p.pixmap.pixel(30, 75).expect("on the page");
    assert!(px.blue() > px.red(), "the second cell is on top: {px:?}");
}

/// Two overlapping type 4 triangles: the second, later in the stream,
/// covers the first where they overlap.
#[test]
fn overlapping_triangles_paint_in_stream_order() {
    let mut s = Stream::default();
    let tris = [
        [(10.0, 10.0), (90.0, 10.0), (50.0, 90.0)],
        [(10.0, 90.0), (90.0, 90.0), (50.0, 10.0)],
    ];
    for (t, colour) in tris.iter().zip([[255u8, 0, 0], [0, 0, 255]]) {
        for &(x, y) in t {
            s.flag(0);
            s.point(x, y);
            s.0.extend(colour);
        }
    }
    let p = render(pdf(4, Space::Rgb, 0, &s.0));
    let px = p.pixmap.pixel(75, 75).expect("on the page");
    assert_eq!(
        (px.red(), px.blue()),
        (0, 255),
        "the later triangle is on top: {px:?}"
    );
}
