//! `RenderOptions::render_limits` (decision 246): every render work ceiling
//! is settable from outside the crate, today's values are the default, and
//! each one, set low, cuts the content it guards while the default does not.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::{RenderLimits, RenderOptions, RenderedPage, render_page_with};

/// Assemble a classic single-page PDF with a correct xref table.
fn build(objects: &[(u32, String)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    let size = objects.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

fn stream(dict: &str, body: &str) -> String {
    format!(
        "<< {dict} /Length {} >>\nstream\n{body}\nendstream",
        body.len()
    )
}

/// A 100 pt page running `content` under `resources`; `extra` from 5 up.
fn page(resources: &str, content: &str, extra: &[(u32, String)]) -> Vec<u8> {
    let mut objects = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_string()),
        (
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".into(),
        ),
        (
            3,
            format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources {resources} >>"),
        ),
        (4, stream("", content)),
    ];
    objects.extend_from_slice(extra);
    build(&objects)
}

fn render(bytes: Vec<u8>, limits: RenderLimits) -> RenderedPage {
    render_at(bytes, limits, 1.0)
}

fn render_at(bytes: Vec<u8>, limits: RenderLimits, scale: f32) -> RenderedPage {
    let doc = Document::from_bytes(bytes).expect("fixture parses");
    let p = page_tree::pages(&doc).expect("page tree").remove(0);
    let options = RenderOptions::default().with_render_limits(limits);
    render_page_with(&doc, &p, scale, &options).expect("render")
}

fn noted(r: &RenderedPage, needle: &str) -> bool {
    format!("{:?}", r.diagnostics).contains(needle)
}

/// Pixels painted something other than the white page.
fn inked(r: &RenderedPage) -> usize {
    let white =
        |p: &&tiny_skia::PremultipliedColorU8| (p.red(), p.green(), p.blue()) == (255, 255, 255);
    r.pixmap.pixels().iter().filter(|p| !white(p)).count()
}

#[test]
fn the_limits_type_is_built_changed_and_read_from_outside() {
    let d = RenderLimits::default();
    assert!(d.is_default() && !d.is_off());
    assert_eq!(d.max_ps_steps, Some(1_000_000));
    assert_eq!(d.max_function_work, Some(1 << 29));
    assert_eq!(d.max_mesh_records, None);
    assert_eq!(d.max_mesh_triangles, Some(4_000_000));
    assert_eq!(d.max_nested_paints, None);
    assert_eq!(d.max_nested_work, Some(1 << 30));
    assert_eq!(d.max_page_content, Some(512 << 20));
    assert_eq!(d.max_coverage, Some(256));
    assert_eq!(d.max_tile_cell_bytes, Some(16 << 20));
    assert_eq!(d.max_tile_copies, Some(4096));
    let mut changed = d.with_max_mesh_triangles(Some(9)).with_max_coverage(None);
    changed.max_tile_copies = Some(3);
    assert_eq!(
        (
            changed.max_mesh_triangles,
            changed.max_coverage,
            changed.max_tile_copies
        ),
        (Some(9), None, Some(3))
    );
    assert!(!changed.is_default() && !changed.is_off());
    let off = RenderLimits::off();
    assert!(off.is_off() && off.max_ps_steps.is_none());
    let options = RenderOptions::default().with_render_limits(changed);
    assert_eq!(options.render_limits, changed);
    assert_eq!(RenderOptions::default().render_limits, d);
}

#[test]
fn limits_are_reachable_by_name() {
    let mut by_name = RenderLimits::default();
    for (i, name) in RenderLimits::NAMES.iter().enumerate() {
        assert!(by_name.set(name, Some(i as u64)), "{name}");
        assert_eq!(by_name.get(name), Some(Some(i as u64)));
    }
    assert_eq!(by_name.max_ps_steps, Some(0));
    assert_eq!(by_name.max_tile_copies, Some(8));
    assert!(!by_name.set("max_everything", None));
    assert_eq!(by_name.get("max_everything"), None);
}

/// A type 1 shading over the page whose type 4 function runs `pops`
/// `1 pop` pairs before answering grey.
fn type1_page(pops: usize) -> Vec<u8> {
    type1_running(&format!("{{ pop pop {} 0.5 }}", "1 pop ".repeat(pops)))
}

/// A type 1 shading over the page running `program`.
fn type1_running(program: &str) -> Vec<u8> {
    let function = stream("/FunctionType 4 /Domain [0 1 0 1] /Range [0 1]", program);
    let shading = "<< /ShadingType 1 /ColorSpace /DeviceGray /Domain [0 1 0 1] \
                   /Matrix [100 0 0 100 0 0] /Function 5 0 R >>";
    page(
        &format!("<< /Shading << /Sh0 {shading} >> >>"),
        "/Sh0 sh",
        &[(5, function)],
    )
}

#[test]
fn the_type_4_step_cap_is_the_operators() {
    let bytes = type1_page(40);
    let capped = render(
        bytes.clone(),
        RenderLimits::default().with_max_ps_steps(Some(20)),
    );
    assert!(
        noted(&capped, "20-step execution cap"),
        "{:?}",
        capped.diagnostics.shading.notes
    );
    assert_eq!(inked(&capped), 0, "every sample failed");
    let default = render(bytes.clone(), RenderLimits::default());
    assert!(!noted(&default, "execution cap"));
    assert_eq!(inked(&default), 100 * 100);
    assert_eq!(inked(&render(bytes, RenderLimits::off())), 100 * 100);
}

#[test]
fn the_function_work_budget_is_the_operators() {
    // At 4x the device is finer than the fixed lattice, so the function
    // is sampled per pixel against the budget.
    // A curved function, so no cell is flat enough to interpolate.
    let bytes = type1_running("{ dup mul exch dup mul add 2 div }");
    let starved = RenderLimits::default().with_max_function_work(Some(1));
    let starved = render_at(bytes.clone(), starved, 4.0);
    assert!(
        noted(&starved, "sampled coarser"),
        "{:?}",
        starved.diagnostics.sample_ops
    );
    let default = render_at(bytes, RenderLimits::default(), 4.0);
    assert!(!noted(&default, "sampled coarser"));
}

#[test]
fn the_coverage_ceiling_is_the_operators() {
    let bytes = page("<< >>", "0 0 1 rg 0 0 100 100 re f", &[]);
    let none = render(
        bytes.clone(),
        RenderLimits::default().with_max_coverage(Some(0)),
    );
    assert!(
        noted(&none, "painted area past"),
        "{:?}",
        none.diagnostics.sample_ops
    );
    assert_eq!(inked(&none), 0);
    assert_eq!(
        inked(&render(bytes.clone(), RenderLimits::default())),
        100 * 100
    );
    assert_eq!(inked(&render(bytes, RenderLimits::off())), 100 * 100);
}

#[test]
fn the_page_content_budget_is_the_operators() {
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100]",
        "0 0 1 rg 0 0 100 100 re f",
    );
    let bytes = page("<< /XObject << /Fm0 5 0 R >> >>", "/Fm0 Do", &[(5, form)]);
    let tight = render(
        bytes.clone(),
        RenderLimits::default().with_max_page_content(Some(30)),
    );
    assert!(
        noted(&tight, "decoded content held past"),
        "{:?}",
        tight.diagnostics.sample_ops
    );
    assert_eq!(inked(&render(bytes, RenderLimits::default())), 100 * 100);
}

#[test]
fn the_nested_paint_budget_is_the_operators() {
    let inner = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100]",
        "0 0 1 rg 0 0 100 100 re f",
    );
    let outer = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
         /Resources << /XObject << /Fm1 6 0 R >> >>",
        "/Fm1 Do",
    );
    let bytes = page(
        "<< /XObject << /Fm0 5 0 R >> >>",
        "/Fm0 Do",
        &[(5, outer), (6, inner)],
    );
    let none = render(
        bytes.clone(),
        RenderLimits::default().with_max_nested_paints(Some(0)),
    );
    assert!(
        noted(&none, "nested paints past"),
        "{:?}",
        none.diagnostics.sample_ops
    );
    assert_eq!(inked(&none), 0);
    assert_eq!(inked(&render(bytes, RenderLimits::default())), 100 * 100);
}

/// A type 4 mesh of `n` side-by-side triangles, each 10 pt wide.
fn mesh_page(n: u32) -> Vec<u8> {
    // Per vertex: flag (8 bits), x and y (32 bits each), grey (8 bits).
    let mut data = Vec::new();
    for i in 0..n {
        let x = i * 10;
        for (vx, vy) in [(x, 0), (x + 10, 0), (x, 100)] {
            data.push(0u8);
            data.extend_from_slice(&scale(vx).to_be_bytes());
            data.extend_from_slice(&scale(vy).to_be_bytes());
            data.push(128);
        }
    }
    let mut five = format!(
        "<< /ShadingType 4 /ColorSpace /DeviceGray /BitsPerCoordinate 32 \
         /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 100 0 100 0 1] /Length {} >>\nstream\n",
        data.len()
    )
    .into_bytes();
    five.extend_from_slice(&data);
    five.extend_from_slice(b"\nendstream");
    build_raw(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
        ),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
              /Resources << /Shading << /Sh0 5 0 R >> >> >>"
                .to_vec(),
        ),
        (4, stream("", "/Sh0 sh").into_bytes()),
        (5, five),
    ])
}

/// `v` of 0..=100 as a 32-bit coordinate under `/Decode [0 100]`.
fn scale(v: u32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let s = (f64::from(v) / 100.0 * f64::from(u32::MAX)).round() as u32;
    s
}

fn build_raw(objects: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    let size = objects.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

#[test]
fn the_mesh_triangle_cap_is_the_operators() {
    let bytes = mesh_page(10);
    let all = inked(&render(bytes.clone(), RenderLimits::default()));
    assert!(all > 4000, "ten triangles cover half the page: {all}");
    let one = render(
        bytes.clone(),
        RenderLimits::default().with_max_mesh_triangles(Some(1)),
    );
    assert!(inked(&one) < all / 4, "one triangle kept: {}", inked(&one));
    assert!(
        noted(&one, "max_mesh_triangles limit of 1"),
        "{:?}",
        one.diagnostics.shading
    );
    assert_eq!(inked(&render(bytes, RenderLimits::off())), all);
}

/// A type 5 lattice of two columns and `rows` rows down the page.
fn lattice_page(rows: u32) -> Vec<u8> {
    let mut data = Vec::new();
    for r in 0..rows {
        let y = r * 100 / (rows - 1);
        for x in [0, 100] {
            data.extend_from_slice(&scale(x).to_be_bytes());
            data.extend_from_slice(&scale(y).to_be_bytes());
            #[allow(clippy::cast_possible_truncation)]
            data.push((r * 255 / (rows - 1)) as u8);
        }
    }
    let mut five = format!(
        "<< /ShadingType 5 /ColorSpace /DeviceGray /BitsPerCoordinate 32 \
         /BitsPerComponent 8 /VerticesPerRow 2 /Decode [0 100 0 100 0 1] /Length {} >>\nstream\n",
        data.len()
    )
    .into_bytes();
    five.extend_from_slice(&data);
    five.extend_from_slice(b"\nendstream");
    build_raw(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
        ),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
              /Resources << /Shading << /Sh0 5 0 R >> >> >>"
                .to_vec(),
        ),
        (4, stream("", "/Sh0 sh").into_bytes()),
        (5, five),
    ])
}

#[test]
fn the_mesh_record_cap_is_the_operators() {
    let bytes = lattice_page(50);
    let coarse = render(
        bytes.clone(),
        RenderLimits::default().with_max_mesh_records(Some(20)),
    );
    assert!(
        noted(&coarse, "past the vertex or triangle ceiling"),
        "{:?}",
        coarse.diagnostics.shading
    );
    let default = render(bytes.clone(), RenderLimits::default());
    assert!(!noted(&default, "past the vertex or triangle ceiling"));
    assert_ne!(coarse.pixmap.data(), default.pixmap.data());
    assert_eq!(
        render(bytes, RenderLimits::off()).pixmap.data(),
        default.pixmap.data()
    );
}

/// A tiling pattern whose `/BBox` is `k` steps wide on each axis.
fn tiling_page(k: u32) -> Vec<u8> {
    let w = 10 * k;
    let pattern = stream(
        &format!(
            "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 {w} {w}] \
             /XStep 10 /YStep 10 /Resources << >>"
        ),
        "0 0 1 rg 0 0 5 5 re f",
    );
    page(
        "<< /Pattern << /P0 5 0 R >> >>",
        "/Pattern cs /P0 scn 0 0 100 100 re f",
        &[(5, pattern)],
    )
}

#[test]
fn the_tile_copies_cap_is_the_operators() {
    let bytes = tiling_page(4);
    let refused = render(
        bytes.clone(),
        RenderLimits::default().with_max_tile_copies(Some(4)),
    );
    assert!(
        noted(&refused, "copies per step"),
        "{:?}",
        refused.diagnostics.sample_ops
    );
    assert_eq!(inked(&refused), 0);
    let default = render(bytes.clone(), RenderLimits::default());
    assert!(inked(&default) > 0);
    assert_eq!(
        render(bytes, RenderLimits::off()).pixmap.data(),
        default.pixmap.data()
    );
}

#[test]
fn the_tile_cell_cap_is_the_operators() {
    let bytes = tiling_page(1);
    let default = render(bytes.clone(), RenderLimits::default());
    let tiny = render(
        bytes,
        RenderLimits::default().with_max_tile_cell_bytes(Some(16)),
    );
    assert_ne!(
        tiny.pixmap.data(),
        default.pixmap.data(),
        "a 2x2 cell is coarser"
    );
}

/// The off switch leaves the depth and cycle guards on: a form that draws
/// itself, a chain of forms deeper than the native stack allows, a type 4
/// program nested past its limit and an unbounded `q` run all render
/// under `RenderLimits::off()` without overflowing the stack.
#[test]
fn off_leaves_the_depth_and_cycle_guards_on() {
    let looped = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
         /Resources << /XObject << /Fm0 5 0 R >> >>",
        "0 0 1 rg 0 0 10 10 re f /Fm0 Do",
    );
    let r = render(
        page("<< /XObject << /Fm0 5 0 R >> >>", "/Fm0 Do", &[(5, looped)]),
        RenderLimits::off(),
    );
    assert!(inked(&r) > 0, "the first paint is drawn");

    let depth = 5000;
    let mut chain: Vec<(u32, String)> = (0..depth)
        .map(|i| {
            let n = 5 + i;
            (
                n,
                stream(
                    &format!(
                        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
                         /Resources << /XObject << /Fm {} 0 R >> >>",
                        n + 1
                    ),
                    "/Fm Do",
                ),
            )
        })
        .collect();
    chain.push((
        5 + depth,
        stream("/Type /XObject /Subtype /Form /BBox [0 0 100 100]", ""),
    ));
    let _ = render(
        page("<< /XObject << /Fm 5 0 R >> >>", "/Fm Do", &chain),
        RenderLimits::off(),
    );

    let nested = format!(
        "{{ pop pop {}0.5{} }}",
        "true { ".repeat(200),
        " } if".repeat(200)
    );
    let _ = render(type1_running(&nested), RenderLimits::off());

    let _ = render(
        page(
            "<< >>",
            &format!("{}0 0 1 rg 0 0 9 9 re f", "q ".repeat(100_000)),
            &[],
        ),
        RenderLimits::off(),
    );
}

/// The limits a render reports as having shaped the page, as data.
fn reached(r: &RenderedPage) -> Vec<&'static str> {
    r.diagnostics.all_limits_reached().names().collect()
}

/// `tripped` names `key` alone, and the default render names nothing.
fn assert_names(key: &str, tripped: &RenderedPage, default: &RenderedPage) {
    assert_eq!(reached(tripped), [key], "{:?}", tripped.diagnostics);
    assert!(reached(default).is_empty(), "{:?}", reached(default));
}

#[test]
fn a_type_1_step_cap_stop_names_max_ps_steps() {
    let bytes = type1_page(40);
    let limits = RenderLimits::default().with_max_ps_steps(Some(20));
    let default = render(bytes.clone(), RenderLimits::default());
    assert_names("max_ps_steps", &render(bytes, limits), &default);
}

#[test]
fn a_ramp_step_cap_stop_names_max_ps_steps_in_a_note() {
    let program = format!("{{ pop {} 0.5 }}", "1 pop ".repeat(40));
    let function = stream("/FunctionType 4 /Domain [0 1] /Range [0 1]", &program);
    let shading = "<< /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 100 0] \
                   /Function 5 0 R >>";
    let bytes = page(
        &format!("<< /Shading << /Sh0 {shading} >> >>"),
        "/Sh0 sh",
        &[(5, function)],
    );
    let limits = RenderLimits::default().with_max_ps_steps(Some(20));
    let capped = render(bytes.clone(), limits);
    assert!(
        noted(&capped, "stopped at the max_ps_steps limit of 20"),
        "{:?}",
        capped.diagnostics.shading.notes
    );
    assert!(noted(&capped, "failed at one or more ramp samples"));
    let default = render(bytes, RenderLimits::default());
    assert!(!noted(&default, "max_ps_steps"));
    assert_names("max_ps_steps", &capped, &default);
}

#[test]
fn a_soft_mask_transfer_step_cap_stop_names_max_ps_steps_in_a_note() {
    let program = format!("{{ {} }}", "1 pop ".repeat(40));
    let function = stream("/FunctionType 4 /Domain [0 1] /Range [0 1]", &program);
    let group = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
         /Group << /S /Transparency /CS /DeviceGray >>",
        "1 g 0 0 100 100 re f",
    );
    let bytes = page(
        "<< /ExtGState << /GS0 << /SMask << /Type /Mask /S /Luminosity \
         /G 6 0 R /TR 5 0 R >> >> >> >>",
        "/GS0 gs 0 0 1 rg 0 0 100 100 re f",
        &[(5, function), (6, group)],
    );
    let limits = RenderLimits::default().with_max_ps_steps(Some(20));
    let capped = render(bytes.clone(), limits);
    assert!(
        noted(
            &capped,
            "gs /SMask /TR: stopped at the max_ps_steps limit of 20"
        ),
        "{:?}",
        capped.diagnostics.sample_ops
    );
    let default = render(bytes, RenderLimits::default());
    assert!(!noted(&default, "max_ps_steps"));
    assert_names("max_ps_steps", &capped, &default);
}

#[test]
fn a_starved_function_budget_names_max_function_work() {
    let bytes = type1_running("{ dup mul exch dup mul add 2 div }");
    let limits = RenderLimits::default().with_max_function_work(Some(1));
    let default = render_at(bytes.clone(), RenderLimits::default(), 4.0);
    assert_names(
        "max_function_work",
        &render_at(bytes, limits, 4.0),
        &default,
    );
}

#[test]
fn a_spent_coverage_ceiling_names_max_coverage() {
    let bytes = page("<< >>", "0 0 1 rg 0 0 100 100 re f", &[]);
    let limits = RenderLimits::default().with_max_coverage(Some(0));
    let default = render(bytes.clone(), RenderLimits::default());
    assert_names("max_coverage", &render(bytes, limits), &default);
}

#[test]
fn a_refused_stream_names_max_page_content() {
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100]",
        "0 0 1 rg 0 0 100 100 re f",
    );
    let bytes = page("<< /XObject << /Fm0 5 0 R >> >>", "/Fm0 Do", &[(5, form)]);
    let limits = RenderLimits::default().with_max_page_content(Some(30));
    let default = render(bytes.clone(), RenderLimits::default());
    assert_names("max_page_content", &render(bytes, limits), &default);
}

#[test]
fn a_refused_nested_paint_names_max_nested_paints() {
    let inner = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100]",
        "0 0 1 rg 0 0 100 100 re f",
    );
    let outer = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
         /Resources << /XObject << /Fm1 6 0 R >> >>",
        "/Fm1 Do",
    );
    let bytes = page(
        "<< /XObject << /Fm0 5 0 R >> >>",
        "/Fm0 Do",
        &[(5, outer), (6, inner)],
    );
    let limits = RenderLimits::default().with_max_nested_paints(Some(0));
    let default = render(bytes.clone(), RenderLimits::default());
    assert_names("max_nested_paints", &render(bytes, limits), &default);
}

#[test]
fn a_cut_triangle_mesh_names_max_mesh_triangles() {
    let bytes = mesh_page(10);
    let limits = RenderLimits::default().with_max_mesh_triangles(Some(1));
    let default = render(bytes.clone(), RenderLimits::default());
    assert_names("max_mesh_triangles", &render(bytes, limits), &default);
}

#[test]
fn a_thinned_lattice_names_max_mesh_records() {
    let bytes = lattice_page(50);
    let limits = RenderLimits::default().with_max_mesh_records(Some(20));
    let default = render(bytes.clone(), RenderLimits::default());
    assert_names("max_mesh_records", &render(bytes, limits), &default);
}

#[test]
fn a_refused_tiling_pattern_names_max_tile_copies() {
    let bytes = tiling_page(4);
    let limits = RenderLimits::default().with_max_tile_copies(Some(4));
    let default = render(bytes.clone(), RenderLimits::default());
    assert_names("max_tile_copies", &render(bytes, limits), &default);
}

#[test]
fn a_coarser_tile_cell_names_max_tile_cell_bytes_in_a_note() {
    let bytes = tiling_page(1);
    let limits = RenderLimits::default().with_max_tile_cell_bytes(Some(16));
    let tiny = render(bytes.clone(), limits);
    assert!(
        noted(&tiny, "to fit max_tile_cell_bytes"),
        "{:?}",
        tiny.diagnostics.sample_ops
    );
    assert_eq!(tiny.diagnostics.content_approximated, 1);
    let default = render(bytes, RenderLimits::default());
    assert!(!noted(&default, "max_tile_cell_bytes"));
    assert_names("max_tile_cell_bytes", &tiny, &default);
}

#[test]
fn a_refused_nested_stream_names_max_nested_work() {
    let inner = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100]",
        "0 0 1 rg 0 0 100 100 re f",
    );
    let outer = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
         /Resources << /XObject << /Fm1 6 0 R >> >>",
        "/Fm1 Do",
    );
    let bytes = page(
        "<< /XObject << /Fm0 5 0 R >> >>",
        "/Fm0 Do",
        &[(5, outer), (6, inner)],
    );
    let limits = RenderLimits::default().with_max_nested_work(Some(0));
    let none = render(bytes.clone(), limits);
    assert!(
        noted(&none, "nested work past"),
        "{:?}",
        none.diagnostics.sample_ops
    );
    assert_eq!(inked(&none), 0);
    let default = render(bytes.clone(), RenderLimits::default());
    assert_names("max_nested_work", &render(bytes, limits), &default);
}
