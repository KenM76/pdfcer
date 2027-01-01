//! PDF Arena adapter for `pdfcer-render`.
//!
//! Protocol (the arena's `medir/adaptadores/comun.h`, shared by every entry):
//!
//! ```text
//! pdf-arena-adapter FILE.pdf SIDE_PX PREFIX PAGE [PAGE...]
//! ```
//!
//! Opens the PDF once, renders each requested 1-based page with its longer
//! side at `SIDE_PX` to `PREFIX_pN.ppm` (binary P6), and prints one JSON line
//! per step as it finishes, so the harness keeps whatever arrived before its
//! timeout:
//!
//! ```text
//! {"paso":"motor","nombre":"pdfcer","version":"..."}
//! {"paso":"abrir","s":0.003,"paginas":12}
//! {"paso":"pagina","n":1,"s":0.31,"pt":[612,792],"px":[773,1000]}
//! {"paso":"pagina","n":99,"error":"..."}
//! ```
//!
//! `s` is wall-clock time for the step; writing the PPM is excluded. The page
//! size in points is the crop box after `/Rotate`, which is what the renderer
//! rasterizes. Nothing here keys on any particular file: the arena's rules
//! forbid special-casing its corpus.
//!
//! What the renderer left out or approximated on a page (a work limit spent,
//! refused nesting, render and image notes) goes to stderr as `pdfcer: page N: ...`;
//! what the loader decided about a damaged file goes there as `pdfcer: load: ...`.
//!
//! Built with the `benchmark-testing` feature, the adapter bundles Noto Sans
//! CJK and hands it to the renderer for text in non-embedded Chinese,
//! Japanese and Korean fonts, and says so once on stderr. Without it such
//! text falls back to the bundled Latin faces; either way it is disclosed.
//! The same feature raises the render work limits (decision 246) to values
//! measured to finish a page within about 57 s at side 1008 on the
//! calibration machine, and names them once on stderr. Memory budgets,
//! depth and cycle guards keep their defaults.

use std::io::{BufWriter, Write};
use std::process::ExitCode;
use std::time::Instant;

use pdfcer_model::document::{Document, LoadAnomaly};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_model::view::DocumentView;
use pdfcer_render::{RenderOptions, render_page_with_view};

fn main() -> ExitCode {
    // Hostile inputs can recurse deeply; the main thread's default stack on
    // Windows (1 MB) is far smaller than the renderer's guards assume.
    let worker = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            pdfcer_render::declare_thread_stack(256 << 20);
            run()
        })
        .expect("spawn render thread");
    worker.join().unwrap_or(ExitCode::from(3))
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 {
        eprintln!("usage: pdf-arena-adapter FILE.pdf SIDE_PX PREFIX PAGE [PAGE...]");
        return ExitCode::from(2);
    }
    let side: u32 = match args[1].parse() {
        Ok(v) if v > 0 => v,
        _ => {
            eprintln!("SIDE_PX must be a positive integer");
            return ExitCode::from(2);
        }
    };
    let prefix = &args[2];
    event(&format!(
        r#"{{"paso":"motor","nombre":"pdfcer","version":{}}}"#,
        json_str(pdfcer_core::build::BuildInfo::current().version)
    ));

    let t = Instant::now();
    let opened = std::fs::read(&args[0])
        .map_err(|e| e.to_string())
        .and_then(|b| Document::from_bytes(b).map_err(|e| e.to_string()))
        .and_then(|d| {
            page_tree::pages_tolerant(&d)
                .map(|p| (d, p))
                .map_err(|e| e.to_string())
        });
    let (doc, tolerant) = match opened {
        Ok(v) => v,
        Err(e) => {
            event(&format!(r#"{{"paso":"abrir","error":{}}}"#, json_str(&e)));
            return ExitCode::from(1);
        }
    };
    disclose_load(&doc);
    for repair in &tolerant.repairs {
        let tail = if repair.drops_pages() {
            "; the other pages are kept"
        } else {
            ""
        };
        eprintln!("pdfcer: load: note: {repair}{tail}");
    }
    let pages = tolerant.pages;
    event(&format!(
        r#"{{"paso":"abrir","s":{:.6},"paginas":{}}}"#,
        t.elapsed().as_secs_f64(),
        pages.len()
    ));

    let view = DocumentView::new(&doc, doc.bytes(), doc.version());
    let opts = render_options();
    for arg in &args[3..] {
        let n: usize = arg.parse().unwrap_or(0);
        match pages.get(n.wrapping_sub(1)) {
            Some(page) => render_one(&view, page, n, side, prefix, &opts),
            None => event(&format!(
                r#"{{"paso":"pagina","n":{n},"error":{}}}"#,
                json_str(&format!("page {arg} out of range (1..={})", pages.len()))
            )),
        }
    }
    ExitCode::SUCCESS
}

/// The render options: the defaults, plus the bundled CJK faces in a
/// `benchmark-testing` build.
fn render_options() -> RenderOptions {
    #[allow(unused_mut)]
    let mut opts = RenderOptions::default();
    #[cfg(feature = "benchmark-testing")]
    {
        use pdfcer_render::{CidCollection, CjkFace, FontData};
        eprintln!(
            "pdfcer: note: benchmark-testing build: bundled Noto Sans CJK faces are used for non-embedded CJK fonts"
        );
        for (c, label, bytes) in [
            (
                CidCollection::Japan1,
                "Noto Sans CJK JP (bundled)",
                pdfcer_fonts_cjk::JAPANESE,
            ),
            (
                CidCollection::Gb1,
                "Noto Sans CJK SC (bundled)",
                pdfcer_fonts_cjk::SIMPLIFIED_CHINESE,
            ),
            (
                CidCollection::Cns1,
                "Noto Sans CJK TC (bundled)",
                pdfcer_fonts_cjk::TRADITIONAL_CHINESE,
            ),
            (
                CidCollection::Korea1,
                "Noto Sans CJK KR (bundled)",
                pdfcer_fonts_cjk::KOREAN,
            ),
        ] {
            opts.fonts
                .insert_cjk(c, CjkFace::new(label, FontData::from_static(bytes)));
        }
    }
    #[cfg(feature = "raised-limits")]
    {
        opts = opts.with_render_limits(raised_limits());
        eprintln!(
            "pdfcer: note: benchmark-testing build: {}",
            raised_note(&raised_limits())
        );
    }
    opts
}

fn render_one(
    view: &DocumentView<'_>,
    page: &Page,
    n: usize,
    side: u32,
    prefix: &str,
    opts: &RenderOptions,
) {
    let (w, h) = visible_size(page);
    // The renderer multiplies `scale` by `/UserUnit` (Table 30), so divide
    // it out here to keep the longest edge at `side` pixels.
    let scale = (f64::from(side) / (w.max(h) * page.user_unit).max(1e-6)) as f32;
    let t = Instant::now();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        render_page_with_view(view, page, scale, opts)
    }));
    let secs = t.elapsed().as_secs_f64();
    let rendered = match caught {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => return page_error(n, &e.to_string()),
        Err(_) => return page_error(n, "renderer panicked"),
    };
    disclose(n, &rendered.diagnostics);
    let (pw, ph) = (rendered.pixmap.width(), rendered.pixmap.height());
    let written = write_ppm(
        &format!("{prefix}_p{n}.ppm"),
        pw,
        ph,
        rendered.pixmap.data(),
    );
    // The next page paints into this image's memory rather than new,
    // unfaulted memory.
    pdfcer_render::recycle_page_image(rendered.pixmap);
    if let Err(e) = written {
        return page_error(n, &format!("cannot write PPM: {e}"));
    }
    event(&format!(
        r#"{{"paso":"pagina","n":{n},"s":{secs:.6},"pt":[{w:.3},{h:.3}],"px":[{pw},{ph}]}}"#
    ));
}

/// Print to stderr what the renderer left out or approximated on page `n`
/// (a work limit spent, a refused nesting, a render note), so a short page
/// is never silent. stdout keeps the arena's protocol.
fn disclose(n: usize, d: &pdfcer_render::Diagnostics) {
    if d.content_truncated > 0 {
        eprintln!(
            "pdfcer: page {n}: warning: content truncated: {} paint(s) or content stream(s) left out because a page work limit was spent",
            d.content_truncated
        );
    }
    if d.content_approximated > 0 {
        eprintln!(
            "pdfcer: page {n}: note: content approximated: {} paint(s) or glyph(s) drawn at reduced quality because a page work limit was spent",
            d.content_approximated
        );
    }
    if d.xobject_depth_overflows > 0 {
        eprintln!(
            "pdfcer: page {n}: note: {} nested content stream(s) refused (past the stack or memory budget, or cyclic)",
            d.xobject_depth_overflows
        );
    }
    if !d.supplied_fonts.is_empty() {
        eprintln!(
            "pdfcer: page {n}: note: {} glyph(s) drawn with supplied faces: {}",
            d.glyphs_supplied,
            d.supplied_fonts.join(", ")
        );
    }
    if d.glyphs_missing_from_substitute > 0 {
        eprintln!(
            "pdfcer: page {n}: note: {} character(s) had no glyph in the substitute face drawing their font",
            d.glyphs_missing_from_substitute
        );
    }
    if d.glyphs_notdef > 0 {
        eprintln!(
            "pdfcer: page {n}: note: {} glyph(s) had no mapping and were drawn as .notdef or omitted",
            d.glyphs_notdef
        );
    }
    if d.type3_glyphs_missing > 0 {
        eprintln!(
            "pdfcer: page {n}: note: {} Type 3 character(s) had no glyph procedure and were not drawn",
            d.type3_glyphs_missing
        );
    }
    if !d.sample_ops.is_empty() {
        eprintln!(
            "pdfcer: page {n}: note: render notes: {}",
            d.sample_ops.join(", ")
        );
    }
    if !d.image_notes.is_empty() {
        eprintln!(
            "pdfcer: page {n}: note: image notes: {}",
            d.image_notes.join(", ")
        );
    }
    if d.color.patterns_unpainted > 0 {
        eprintln!(
            "pdfcer: page {n}: note: {} pattern paint(s) put nothing on the page",
            d.color.patterns_unpainted
        );
    }
    if !d.color.notes.is_empty() {
        eprintln!(
            "pdfcer: page {n}: note: colour notes: {}",
            d.color.notes.join("; ")
        );
    }
    if !d.shading.notes.is_empty() {
        eprintln!(
            "pdfcer: page {n}: note: shading notes: {}",
            d.shading.notes.join("; ")
        );
    }
}

/// Print to stderr what the loader decided about a damaged file: one line per
/// kind of decision, with a count.
fn disclose_load(doc: &Document) {
    if let Some(r) = doc.recovery() {
        eprintln!(
            "pdfcer: load: note: cross-reference rebuilt by scan ({:?}): {} file-level object(s), {} from object streams, {} dropped, {} not examined (work limit), {} encrypted object stream(s) not searched",
            r.reason,
            r.file_level_objects,
            r.objstm_objects,
            r.objects_dropped.len(),
            r.candidates_unexamined,
            r.objstm_encrypted_skipped
        );
    }
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for a in doc.load_anomalies() {
        if let LoadAnomaly::SizeUnderReported {
            size,
            highest,
            kept,
        } = a
        {
            eprintln!(
                "pdfcer: load: note: trailer /Size {size} under-reports (highest object {highest}); {kept} listed object(s) at or above it kept"
            );
            continue;
        }
        match counts.iter_mut().find(|(k, _)| *k == a.kind()) {
            Some((_, n)) => *n += 1,
            None => counts.push((a.kind(), 1)),
        }
    }
    for (kind, n) in counts {
        eprintln!("pdfcer: load: note: {kind} x{n}");
    }
}

/// The crop box's size in points after `/Rotate` (ISO 32000-2 §7.7.3.3).
fn visible_size(page: &Page) -> (f64, f64) {
    let (w, h) = (page.crop_box.width().abs(), page.crop_box.height().abs());
    if page.rotate % 180 == 90 {
        (h, w)
    } else {
        (w, h)
    }
}

/// Binary PPM (P6). The pixmap is premultiplied RGBA on a white backdrop, so
/// every pixel is opaque and its RGB is the composited colour.
fn write_ppm(path: &str, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    let mut out = BufWriter::new(std::fs::File::create(path)?);
    write!(out, "P6\n{w} {h}\n255\n")?;
    for px in rgba.as_chunks::<4>().0 {
        out.write_all(&px[..3])?;
    }
    out.flush()
}

fn page_error(n: usize, msg: &str) {
    event(&format!(
        r#"{{"paso":"pagina","n":{n},"error":{}}}"#,
        json_str(msg)
    ));
}

fn event(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                o.push('\\');
                o.push(c);
            }
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The stderr note naming every limit the raised-limits build changed.
#[cfg(feature = "raised-limits")]
fn raised_note(limits: &pdfcer_render::RenderLimits) -> String {
    let default = pdfcer_render::RenderLimits::default();
    let changed: Vec<String> = pdfcer_render::RenderLimits::NAMES
        .iter()
        .filter(|n| limits.get(n) != default.get(n))
        .map(|n| match limits.get(n).flatten() {
            Some(v) => format!("{n} {v}"),
            None => format!("{n} unlimited"),
        })
        .collect();
    format!("render work limits raised: {}", changed.join(", "))
}

/// The render work limits of a `benchmark-testing` build.
#[cfg(feature = "raised-limits")]
fn raised_limits() -> pdfcer_render::RenderLimits {
    pdfcer_render::RenderLimits::default()
        .with_max_ps_steps(Some(16_000_000))
        .with_max_function_work(Some(1 << 32))
        .with_max_mesh_records(Some(3_000_000))
        .with_max_mesh_triangles(Some(24_000_000))
        .with_max_coverage(Some(2048))
        .with_max_nested_work(Some(1 << 31))
}
