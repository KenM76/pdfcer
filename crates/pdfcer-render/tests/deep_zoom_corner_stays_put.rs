//! At deep zoom a corner renders where the page-to-device mapping puts it.
//!
//! Each case renders a 200-pixel region centred on a corner whose path,
//! glyph or image begins `d` points away, and measures the corner's device
//! position to a fraction of a pixel from anti-aliased coverage. The
//! expectation is the `f64` mapping of [`region_base_geometry`]: the same
//! one a shell uses to put the pointer over that corner.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_render::font::program::FontProgram;
use pdfcer_render::font::{FallbackKey, FontEnvironment};
use pdfcer_render::{RenderOptions, region_base_geometry, render_page_region};

const PAGE: (f64, f64) = (3370.0, 2384.0);
/// The corner of interest: non-integers far from the page origin.
const C: (f64, f64) = (2301.37, 1600.123);
/// Region half-size and probe distance from the corner, in device pixels.
const HALF_PX: f64 = 100.0;
const PROBE_PX: u32 = 40;
/// Distances from the content's own origin to the corner, in points.
const DISTANCES: [f64; 3] = [5.0, 50.0, 500.0];
/// Device pixels per point: 1e6 %, 1e7 %, 1e8 % and 1e9 % zoom.
const SCALES: [f32; 4] = [1.0e4, 1.0e5, 1.0e6, 1.0e7];
/// The bound every case must meet, in device pixels.
const BOUND_PX: f64 = 0.5;

fn pdf(content: &[u8], resources: &str) -> Vec<u8> {
    pdf_with(content, resources, "", Vec::new())
}

/// [`pdf`] with `page_extra` in the page dictionary and `extra` as objects
/// 5 onwards.
fn pdf_with(content: &[u8], resources: &str, page_extra: &str, extra: Vec<Vec<u8>>) -> Vec<u8> {
    let (w, h) = PAGE;
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] \
             /Contents 4 0 R /Resources << {resources} >> {page_extra} >>"
        )
        .into_bytes(),
    ];
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend_from_slice(content);
    stream.extend_from_slice(b"\nendstream");
    objects.push(stream);
    objects.extend(extra);
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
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

/// Which quadrant around the corner, in device space, the content covers.
#[derive(Clone, Copy)]
enum Quadrant {
    LeftBelow,
    RightBelow,
    LeftAbove,
}

/// What a case measures: the covered quadrant, or a stroke's centre lines.
#[derive(Clone, Copy)]
enum Probe {
    Corner(Quadrant),
    StrokeCentre,
}

/// The measured device position of `corner` minus its exact one, in pixels.
fn error_px(
    content: &[u8],
    resources: &str,
    corner: (f64, f64),
    scale: f32,
    probe: Probe,
) -> (f64, f64) {
    error_px_in(pdf(content, resources), corner, scale, probe)
}

/// [`error_px`] for a whole file.
fn error_px_in(file: Vec<u8>, corner: (f64, f64), scale: f32, probe: Probe) -> (f64, f64) {
    let doc = Document::from_bytes(file).expect("synthetic page loads");
    let pages = page_tree::pages(&doc).expect("pages");
    let half = HALF_PX / f64::from(scale);
    let region = Rect::from_corners(
        corner.0 - half,
        corner.1 - half,
        corner.0 + half,
        corner.1 + half,
    );
    let geometry = region_base_geometry(&pages[0], scale, region).expect("region maps");
    let (ex, ey) = geometry.page_to_device(corner.0, corner.1);
    let r = render_page_region(
        &doc.view(),
        &pages[0],
        scale,
        region,
        &RenderOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{scale}x must render: {e}"));
    let (w, h) = (r.pixmap.width(), r.pixmap.height());
    let cover =
        |x: u32, y: u32| 1.0 - f64::from(r.pixmap.pixel(x, y).map_or(255, |c| c.red())) / 255.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (cx, cy) = (
        ex.round().clamp(0.0, f64::from(w - 1)) as u32,
        ey.round().clamp(0.0, f64::from(h - 1)) as u32,
    );
    let row = |y: u32| (0..w).map(|x| cover(x, y)).sum::<f64>();
    let col = |x: u32| (0..h).map(|y| cover(x, y)).sum::<f64>();
    let centre = |samples: Vec<(f64, f64)>| {
        let total: f64 = samples.iter().map(|s| s.1).sum();
        samples.iter().map(|s| s.0 * s.1).sum::<f64>() / total
    };
    let (mx, my) = match probe {
        Probe::Corner(Quadrant::LeftBelow) => {
            (row(cy + PROBE_PX), f64::from(h) - col(cx - PROBE_PX))
        }
        Probe::Corner(Quadrant::RightBelow) => (
            f64::from(w) - row(cy + PROBE_PX),
            f64::from(h) - col(cx + PROBE_PX),
        ),
        Probe::Corner(Quadrant::LeftAbove) => (row(cy - PROBE_PX), col(cx - PROBE_PX)),
        Probe::StrokeCentre => (
            centre(
                (0..w)
                    .map(|x| (f64::from(x) + 0.5, cover(x, cy + PROBE_PX)))
                    .collect(),
            ),
            centre(
                (0..h)
                    .map(|y| (f64::from(y) + 0.5, cover(cx - PROBE_PX, y)))
                    .collect(),
            ),
        ),
    };
    (mx - ex, my - ey)
}

fn check(what: &str, case: impl Fn(f64, f32) -> (f64, f64)) {
    check_up_to(what, f64::INFINITY, case);
}

/// [`check`] over the cases whose content extent `d` (pt) times scale is at
/// most `max_extent_px`.
fn check_up_to(what: &str, max_extent_px: f64, case: impl Fn(f64, f32) -> (f64, f64)) {
    let mut worst = 0.0_f64;
    let mut report = String::new();
    for d in DISTANCES {
        for s in SCALES
            .into_iter()
            .filter(|&s| d * f64::from(s) <= max_extent_px)
        {
            let (dx, dy) = case(d, s);
            report.push_str(&format!("{what} d={d} scale={s}: ({dx:.4}, {dy:.4})\n"));
            // NaN = no ink on the probe line: the edge left the region.
            let e = |v: f64| if v.is_nan() { f64::INFINITY } else { v.abs() };
            worst = worst.max(e(dx)).max(e(dy));
        }
    }
    println!("{report}");
    assert!(worst <= BOUND_PX, "{what}: worst {worst} px\n{report}");
}

#[test]
fn a_filled_corner_stays_under_its_mapping() {
    let (cx, cy) = C;
    check("fill", |d, s| {
        let c = format!(
            "0 0 0 rg {} {} m {cx} {} l {cx} {cy} l {} {cy} l h f",
            cx - d,
            cy - d,
            cy - d,
            cx - d
        );
        error_px(c.as_bytes(), "", C, s, Probe::Corner(Quadrant::LeftBelow))
    });
}

#[test]
fn a_clipped_corner_stays_under_its_mapping() {
    let (cx, cy) = C;
    let (pw, ph) = PAGE;
    check("clip", |d, s| {
        let c = format!(
            "{} {} m {cx} {} l {cx} {cy} l {} {cy} l h W n 0 0 0 rg 0 0 {pw} {ph} re f",
            cx - d,
            cy - d,
            cy - d,
            cx - d
        );
        error_px(c.as_bytes(), "", C, s, Probe::Corner(Quadrant::LeftBelow))
    });
}

#[test]
fn a_stroked_corner_stays_under_its_mapping() {
    let (cx, cy) = C;
    check("stroke", |d, s| {
        let width = 10.0 / f64::from(s);
        let c = format!(
            "0 0 0 RG {width} w {} {cy} m {cx} {cy} l {cx} {} l S",
            cx - d,
            cy - d
        );
        error_px(c.as_bytes(), "", C, s, Probe::StrokeCentre)
    });
}

#[test]
fn an_image_sample_boundary_stays_under_its_mapping() {
    // A 2x2 grey image, top-left sample black, centred on the corner: the
    // corner is where its four samples meet, `d` from the image's origin.
    let (cx, cy) = C;
    check("image", |d, s| {
        let mut c = format!(
            "q {} 0 0 {} {} {} cm BI /W 2 /H 2 /CS /G /BPC 8 ID ",
            2.0 * d,
            2.0 * d,
            cx - d,
            cy - d
        )
        .into_bytes();
        c.extend_from_slice(&[0x00, 0xFF, 0xFF, 0xFF]);
        c.extend_from_slice(b" EI Q");
        error_px(&c, "", C, s, Probe::Corner(Quadrant::LeftAbove))
    });
}

#[test]
fn a_glyph_corner_stays_under_its_mapping() {
    // The bundled Helvetica `I` is a rectangle; its top-left corner is read
    // from the font program, so the expectation is exact.
    let env = FontEnvironment::bundled();
    let face = env.fallback(FallbackKey::Sans).expect("bundled Helvetica");
    let program = FontProgram::parse(face.bytes()).expect("bundled face parses");
    let gid = program.glyph_for_name("I").expect("I");
    let bounds = program
        .outline(gid)
        .expect("outline")
        .expect("I has one")
        .bounds();
    let upem = f64::from(program.upem());
    let (gl, gt) = (
        f64::from(bounds.left()) / upem,
        f64::from(bounds.bottom()) / upem,
    );
    let font = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >>";
    check("text", |d, s| {
        // Size `d`, origin placed so the stem's top-left corner is `C`.
        let (ox, oy) = (C.0 - gl * d, C.1 - gt * d);
        let c = format!("0 0 0 rg BT /F1 {d} Tf 1 0 0 1 {ox} {oy} Tm (I) Tj ET");
        error_px(
            c.as_bytes(),
            font,
            C,
            s,
            Probe::Corner(Quadrant::RightBelow),
        )
    });
}

#[test]
fn an_annotation_corner_stays_under_its_mapping() {
    // A /Square whose appearance fills its /BBox, fitted to /Rect by §12.5.5;
    // C is the /Rect's top-right corner.
    check("annotation", |d, s| {
        let rect = format!("[{} {} {} {}]", C.0 - d, C.1 - d, C.0, C.1);
        let annot = format!("<< /Type /Annot /Subtype /Square /Rect {rect} /AP << /N 6 0 R >> >>");
        let ap = b"0 0 0 rg 0 0 1 1 re f";
        let mut form = format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 1 1] /Length {} >>\nstream\n",
            ap.len()
        )
        .into_bytes();
        form.extend_from_slice(ap);
        form.extend_from_slice(b"\nendstream");
        let file = pdf_with(b"", "", "/Annots [5 0 R]", vec![annot.into_bytes(), form]);
        error_px_in(file, C, s, Probe::Corner(Quadrant::LeftBelow))
    });
}

#[test]
fn the_region_mapping_inverts_exactly_at_every_zoom() {
    // The GUI's pointer -> page mapping. The region snaps to whole pixels, so
    // C lands within a pixel of the raster centre; a device position goes to the page
    // and back to within 1e-4 px at every tested zoom (f64 page coordinates near
    // 2300 pt resolve 2.6e-13 pt, 2.6e-6 px at 1e7).
    for scale in SCALES {
        let half = HALF_PX / f64::from(scale);
        let region = Rect::from_corners(C.0 - half, C.1 - half, C.0 + half, C.1 + half);
        let doc = Document::from_bytes(pdf(b"", "")).expect("synthetic page loads");
        let pages = page_tree::pages(&doc).expect("pages");
        let g = region_base_geometry(&pages[0], scale, region).expect("region maps");
        let (cx, cy) = g.page_to_device(C.0, C.1);
        assert!(
            (cx - HALF_PX).abs() <= 1.0 && (cy - HALF_PX).abs() <= 1.0,
            "{scale}: {cx},{cy}"
        );
        for (x, y) in [(0.0, 0.0), (37.25, 151.5), (199.0, 3.0)] {
            let (px, py) = g.device_to_page(x, y).expect("invertible");
            let (bx, by) = g.page_to_device(px, py);
            assert!(
                (bx - x).abs() < 1e-4 && (by - y).abs() < 1e-4,
                "{scale}: ({x},{y}) -> ({bx},{by})"
            );
        }
    }
}

/// A shading is evaluated in `f32` relative to the point under pixel
/// `(0, 0)`, so its own boundaries sit to `f32` precision of the shading's
/// extent: about `d × 2^-24 × scale` px. Measured where that is well under
/// half a pixel; without the rebase these cases are 3 to 33 px off.
const SHADING_EXTENT_PX: f64 = 1.0e6;

/// A black constant function of one input, for axial and radial shadings.
const BLACK_1IN: &str = "/Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [0] /N 1 >>";

/// Paint `shading` with `sh` under a clip that ends at the corner's `y`,
/// so the corner's `x` edge is the shading's own.
fn sh_case(shading: &str, s: f32) -> (f64, f64) {
    let (pw, _) = PAGE;
    let c = format!("0 0 {pw} {} re W n /S sh", C.1);
    let res = format!("/Shading << /S {shading} >>");
    error_px(c.as_bytes(), &res, C, s, Probe::Corner(Quadrant::LeftBelow))
}

#[test]
fn an_axial_shading_edge_stays_under_its_mapping() {
    // Extend [true false]: ink stops exactly at the axis end, the corner's x.
    let (cx, cy) = C;
    check_up_to("axial", SHADING_EXTENT_PX, |d, s| {
        let sh = format!(
            "<< /ShadingType 2 /ColorSpace /DeviceGray /Coords [{} {cy} {cx} {cy}] \
             {BLACK_1IN} /Extend [true false] >>",
            cx - d
        );
        sh_case(&sh, s)
    });
}

#[test]
fn an_axial_pattern_edge_stays_under_its_mapping() {
    // Pattern space is half page space (§8.7.3.1), so `/Matrix` is on the route.
    let (cx, cy) = C;
    let (pw, _) = PAGE;
    check_up_to("axial pattern", SHADING_EXTENT_PX, |d, s| {
        let res = format!(
            "/Pattern << /P << /PatternType 2 /Matrix [2 0 0 2 0 0] /Shading << \
             /ShadingType 2 /ColorSpace /DeviceGray /Coords [{} {} {} {}] {BLACK_1IN} \
             /Extend [true false] >> >> >>",
            (cx - d) / 2.0,
            cy / 2.0,
            cx / 2.0,
            cy / 2.0
        );
        let c = format!("/Pattern cs /P scn 0 0 {pw} {cy} re f");
        error_px(c.as_bytes(), &res, C, s, Probe::Corner(Quadrant::LeftBelow))
    });
}

#[test]
fn a_radial_shading_edge_stays_under_its_mapping() {
    // A disc of radius d whose rightmost point is the corner; within the
    // 40-pixel probe offset the circle departs from vertical by < 0.02 px.
    let (cx, cy) = C;
    check_up_to("radial", SHADING_EXTENT_PX, |d, s| {
        let sh = format!(
            "<< /ShadingType 3 /ColorSpace /DeviceGray /Coords [{0} {cy} 0 {0} {cy} {d}] \
             {BLACK_1IN} >>",
            cx - d
        );
        sh_case(&sh, s)
    });
}

#[test]
fn a_function_based_shading_corner_stays_under_its_mapping() {
    // Domain [0 1 0 1] mapped onto the d-square whose top-right is the corner.
    let (cx, cy) = C;
    check_up_to("function-based", SHADING_EXTENT_PX, |d, s| {
        let f = b"{ pop pop 0 }";
        let obj = format!(
            "<< /ShadingType 1 /ColorSpace /DeviceGray /Domain [0 1 0 1] \
             /Matrix [{d} 0 0 {d} {} {}] /Function 5 0 R >>",
            cx - d,
            cy - d
        );
        let mut func = format!(
            "<< /FunctionType 4 /Domain [0 1 0 1] /Range [0 1] /Length {} >>\nstream\n",
            f.len()
        )
        .into_bytes();
        func.extend_from_slice(f);
        func.extend_from_slice(b"\nendstream");
        let res = format!("/Shading << /S {obj} >>");
        let file = pdf_with(b"/S sh", &res, "", vec![func]);
        error_px_in(file, C, s, Probe::Corner(Quadrant::LeftBelow))
    });
}

#[test]
fn a_mesh_shading_corner_stays_under_its_mapping() {
    check_up_to("mesh", SHADING_EXTENT_PX, mesh_case);
}

#[test]
fn a_mesh_triangle_wider_than_i32_pixels_still_renders() {
    // 500 pt at 10^7 is 5e9 device pixels: the triangle's span saturates
    // rather than overflowing, and the corner is still found.
    let (x, y) = mesh_case(500.0, 1.0e7);
    assert!(x.is_finite() && y.is_finite());
}

/// Two black triangles tiling the d-square whose top-right is the corner,
/// 32-bit coordinates decoded across exactly that square (§8.7.4.5.5).
fn mesh_case(d: f64, s: f32) -> (f64, f64) {
    let (cx, cy) = C;
    let mut data = Vec::new();
    for (x, y) in [(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)] {
        data.push(0_u8);
        data.extend_from_slice(&(u32::MAX * x).to_be_bytes());
        data.extend_from_slice(&(u32::MAX * y).to_be_bytes());
        data.push(0);
    }
    let mut mesh = format!(
        "<< /ShadingType 4 /ColorSpace /DeviceGray /BitsPerCoordinate 32 \
         /BitsPerComponent 8 /BitsPerFlag 8 /Decode [{} {cx} {} {cy} 0 1] \
         /Length {} >>\nstream\n",
        cx - d,
        cy - d,
        data.len()
    )
    .into_bytes();
    mesh.extend_from_slice(&data);
    mesh.extend_from_slice(b"\nendstream");
    let file = pdf_with(b"/S sh", "/Shading << /S 5 0 R >>", "", vec![mesh]);
    error_px_in(file, C, s, Probe::Corner(Quadrant::LeftBelow))
}
