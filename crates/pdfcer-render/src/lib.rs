//! # pdfcer-render — headless rasterizer (draw-ops → pixels)
//!
//! Turns a loaded document's pages into pixmaps: content-stream
//! interpretation ([`interpret`]) over a CPU rasterizer (`tiny-skia`,
//! the `PRIOR_ART.md`/decision-001 selection — pure Rust, no GPU, no
//! windowing, WASM-clean). "Headless" is the whole point:
//! `render page 3 to PNG` must work on a server with no display, which
//! is also what makes the future web fork and `pdfcer render-page`
//! possible from one code path. Spec basis for the page-level geometry
//! here: `iso32000__s__8.3.md` (device space, y-axis, CTM),
//! `iso32000__s__7.7.3.md` (CropBox clipping, clockwise `/Rotate`).
//!
//! ## Quick start
//!
//! Everything below is reachable from this crate alone: `pdfcer_model` is
//! re-exported, and all three examples build with
//! `default-features = false` (no OCR, signing or 3D code in the graph).
//!
//! Render page 1 at 300 DPI with a cancel token another thread may trip:
//!
//! ```
//! # fn one_page_pdf() -> Vec<u8> {
//! #     let content = "BT /F1 24 Tf 72 700 Td (Hello, pdfcer) Tj ET\n";
//! #     let objects = [
//! #         "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
//! #         "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
//! #         "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
//! #           /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
//! #         format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
//! #         "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
//! #     ];
//! #     let mut pdf = b"%PDF-1.7\n".to_vec();
//! #     let mut offsets = Vec::new();
//! #     for (i, body) in objects.iter().enumerate() {
//! #         offsets.push(pdf.len());
//! #         pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
//! #     }
//! #     let xref = pdf.len();
//! #     pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
//! #     for o in offsets {
//! #         pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
//! #     }
//! #     pdf.extend_from_slice(
//! #         format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
//! #     );
//! #     pdf
//! # }
//! use pdfcer_render::pdfcer_model::{document::Document, page_tree};
//! use pdfcer_render::{RenderOptions, cancel::RenderCancel, render_page_with_view};
//!
//! let doc = Document::from_bytes(one_page_pdf())?;
//! let page = &page_tree::pages(&doc)?[0];
//! let cancel = RenderCancel::new(); // clone it to the thread that may cancel
//! let mut options = RenderOptions::default();
//! options.cancel = Some(cancel.clone());
//! let rendered = render_page_with_view(&doc.view(), page, 300.0 / 72.0, &options)?;
//! assert_eq!(rendered.pixmap.width(), 2550); // 8.5 in at 300 DPI
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The page as SVG, keeping text as `<text>` where it can, and
//! what fell back (here the unembedded Helvetica becomes outlines):
//!
//! ```
//! # fn one_page_pdf() -> Vec<u8> {
//! #     let content = "BT /F1 24 Tf 72 700 Td (Hello, pdfcer) Tj ET\n";
//! #     let objects = [
//! #         "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
//! #         "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
//! #         "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
//! #           /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
//! #         format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
//! #         "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
//! #     ];
//! #     let mut pdf = b"%PDF-1.7\n".to_vec();
//! #     let mut offsets = Vec::new();
//! #     for (i, body) in objects.iter().enumerate() {
//! #         offsets.push(pdf.len());
//! #         pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
//! #     }
//! #     let xref = pdf.len();
//! #     pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
//! #     for o in offsets {
//! #         pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
//! #     }
//! #     pdf.extend_from_slice(
//! #         format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
//! #     );
//! #     pdf
//! # }
//! use pdfcer_render::pdfcer_model::{document::Document, page_tree};
//! use pdfcer_render::RenderOptions;
//! use pdfcer_render::svg::{SvgOptions, SvgText, export_svg};
//!
//! let doc = Document::from_bytes(one_page_pdf())?;
//! let page = &page_tree::pages(&doc)?[0];
//! let mut svg = SvgOptions::default();
//! svg.text = SvgText::KeepText;
//! let out = export_svg(&doc, page, &RenderOptions::default(), &svg)?;
//! assert!(out.svg.starts_with("<svg"));
//! let t = &out.outcome.text;
//! println!("{} runs as text, {} not an embedded font", t.runs_as_text, t.fallback_not_sfnt);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! ## Panics
//!
//! Non-test code on these paths does not panic on any input. The few
//! functions that index slices directly (`tools/panic-allows-baseline.txt`)
//! use fixed-size arrays with constant indices or check the length first;
//! `pdfcer-fonts`' PDFDocEncoding table is a `const fn`, so a bad index
//! fails the build rather than a run.
//!
//! ## Load-bearing invariant
//!
//! Zero GUI/windowing dependencies (docs/ARCHITECTURE.md §3), verified
//! by `cargo tree` in CI (a CPU rasterizer is explicitly fine; a
//! windowing toolkit is not). `pdfce-gui` displays these pixmaps;
//! `pdfcer render-page` writes them to PNG; the WASM fork reuses
//! both paths unchanged.
//!
//! ## Page → device geometry (this module's own job)
//!
//! PDF user space is y-UP with its origin at the page's lower-left;
//! raster device space is y-DOWN with the origin at the top-left. The
//! base device CTM therefore composes, in order (§8.3.4 row-vector
//! convention):
//! 1. translate the resolved **CropBox** (the visible region — Table
//!    30: content "shall be clipped to this rectangle") to the origin;
//! 2. flip y and scale by the zoom factor;
//! 3. apply the page's **`/Rotate`** (CLOCKWISE quarter-turns at
//!    display time, Table 30 — note the opposite sense from §8.3.3's
//!    counter-clockwise rotation matrices), swapping the pixmap's
//!    width/height for 90°/270°.
//!
//! ## Honesty contract
//!
//! Rendering is best-effort by design at this Pass (images and shadings
//! are recognized-but-deferred; text renders, but a font with no
//! embedded program is drawn with a bundled substitute face), and every
//! shortfall is COUNTED in [`interpret::Diagnostics`] and returned with
//! the pixels — the caller can always tell a faithful raster from a
//! partial one ("fuzzy, never sneaky").
//!
//! For text specifically, three counters answer three different
//! questions an operator actually asks (decision 004 §6.4, rule R20):
//! `glyphs_substituted` + `substituted_fonts` ("are these the
//! document's own letterforms?"), `glyphs_notdef` ("is anything
//! missing?"), and `fonts_unsupported` ("was any text skipped
//! outright?"). A shell that renders pages is expected to surface
//! these; they are not decoration.

#![forbid(unsafe_code)]
// Panic-free, as in pdfcer-core: the rasteriser consumes untrusted content
// streams and images. Tests opt out per module. A per-pixel loop whose bound
// holds by construction may allow `indexing_slicing` on its smallest item,
// with the bound stated beside it.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub mod annot;
/// The four NON-SEPARABLE blend modes (ISO 32000-1 §11.3.5.3, Table 137),
/// computed by pdfcer because the rasteriser's are measurably wrong —
/// see the module docs and `ARCHITECTURE.md` §12 decision 066.
mod banding;
mod blend_flatten;
pub mod blend_nonsep;
pub mod cancel;
pub(crate) mod canvas;
pub mod cid_cmap;
mod cid_collection;
mod cid_substitute;
mod cid_widths;
/// Reuse of identical clip masks within one render — see the module's
/// own docs for the census that justified it.
mod clip_band;
pub(crate) mod clip_cache;
pub(crate) mod clip_pool;
pub(crate) mod cmyk_buffer;
pub(crate) mod cmyk_paint;
pub mod color;
pub mod compositor;
pub mod convert_colours;
mod cover_fill;
mod coverage_warning;
mod deep_zoom;
mod dense_fill;
pub(crate) mod device_clip;
pub mod display_list;
mod divergence;
pub mod edit_preview;
mod exact_over;
pub mod export;
mod export_sites;
pub mod font;
mod font_memo;
mod form_memo;
mod glyph_mask;
mod gouraud;
#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "gpu")]
pub use gpu::glsl::{GLSL_ES_300_FRAGMENT, GLSL_ES_300_VERTEX};
#[cfg(feature = "gpu")]
pub use gpu::scene::{GpuRefusal, GpuScene, IntTexture, SCENE_TEXTURE_ROWS, SCENE_TEXTURE_WIDTH};
pub mod gstate;
pub mod icc;
pub mod image;
mod image_memo;
mod image_over;
pub mod interpret;
mod invisible_text;
pub mod layer_state;
pub mod mask;
mod mask_fill;
mod mask_memo;
mod mask_source;
pub mod mesh;
pub(crate) mod minify;
mod miter_tip;
pub mod overprint;
mod overprint_preview;
pub mod page_budget;
mod page_overprint;
pub mod parallel;
mod pixel_runs;
pub mod plates;
mod print_face;
pub mod profile;
mod separation_preview;
pub mod shading;
mod simple_widths;
mod stack_room;
mod supersample;
pub mod svg;
mod svg_text;
mod tac;
pub mod text;
mod tile_memo;
pub(crate) mod tiling;
pub mod type3;
mod visual_compare;
mod visual_diff;
mod visual_match;
mod white_margins;
#[doc(hidden)]
pub mod writer_seam;
pub mod xfa;

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::Page;
use tiny_skia::{Pixmap, Transform};

// `DocumentView` is a parameter type of this crate's public entry points
// ([`render_page_view`], [`render_page_with_view`]), so it is re-exported
// rather than merely imported — the Rust API Guidelines' rule against
// naming a dependency's type in a public signature without giving
// consumers a way to name it through this crate (same reason `tiny_skia`
// is re-exported above).
#[doc(inline)]
pub use pdfcer_model::view::DocumentView;

/// The object model this crate renders, re-exported so a consumer depending
/// only on `pdfcer-render` can open documents and walk their pages.
pub use pdfcer_model;

// The annotation scope and its Table 169 classification are named in
// `RenderOptions`' public surface, so they are re-exported at the crate
// root alongside it — a shell should not have to know they live in
// `annot` to write `pdfcer_render::AnnotationScope::Document`.
pub use annot::{
    AnnotationClass, AnnotationScope, FieldHighlight, FreeTextC, MarkupWithoutAp, NeedAppearances,
    WidgetsWithoutAp,
};
pub use pdfcer_annot::options::AnnotationOpacity;
// The §8.6 colour-space model and its disclosures. `ColorDiagnostics` is a
// field of `Diagnostics`, which is already re-exported here, so a shell
// reading `diagnostics.color.tint_transform_not_applied` must be able to
// name its type without knowing which module it lives in.
pub use color::{ColorDiagnostics, ColorSpace, ColorState, Colorant, DeviceSpace};
pub use coverage_warning::{
    CoverageMask, CoverageWarning, coverage_warning_mask, coverage_warning_masks,
};
pub use display_list::{
    BAND_ROW_LATTICE, BandBlocker, ClipId, DisplayList, DisplayListKey, ExportTally, PoisonReason,
    display_list_budget, record_page,
};
pub use font::{
    CidCollection, CjkFace, CjkLoader, EdgeAntialiasing, FallbackKey, FontData, FontEnvironment,
    GlyphRaster, GlyphSource, ImageEdges, InkProbe, InkProbeSource, PageBackdrop, RenderOptions,
    RenderPolicy, SUPERSAMPLE_FACTOR, StrokeDisplay, SubPixelFill, TextStrokeWidth,
};
pub use interpret::{BlendSpaceFrom, Diagnostics};
pub use invisible_text::InvisibleTextPaint;
pub use layer_state::{LayerVisibility, UnregisteredGroup};
pub use overprint_preview::OverprintPreview;
pub use page_overprint::{PageOverprint, page_overprint};
pub use pdfcer_separations::{MAX_SOFT_PROOF_PROFILE_BYTES, SoftProof, SoftProofError};
pub use separation_preview::{PROCESS_INKS, SeparationPreview};
pub use shading::{ColorRamp, Geometry, PaintRoute, Shading, ShadingDiagnostics, ShadingFunction};
pub use stack_room::{ASSUMED_THREAD_STACK, declare_thread_stack, thread_stack};
pub use tac::{TacMeter, TacRaster, total_area_coverage};
pub use visual_compare::{
    INSERTED_PAGE_NOTE, PageMatch, PagePair, VisualCompareError, VisualCompareOptions,
    VisualCompareReport, VisualRegion, visual_compare,
};
pub use visual_diff::{
    ChangedRegion, PageDiff, VisualDiffError, VisualDiffOptions, diff_heatmap, diff_rendered,
    visual_diff,
};
pub use white_margins::{
    WHITE_MARGIN_SCALE, WHITE_MARGIN_THRESHOLD, WhiteMarginCrop, WhiteMarginError,
    white_margin_crop,
};
// `RenderedPage::pixmap` is a public field of a `tiny_skia` type, so this
// crate must re-export `tiny_skia` or every consumer has to add its own
// dependency on it and guess a compatible version — the Rust API
// Guidelines' rule against exposing a dependency's types without
// re-exporting the dependency. `pdfce-gui` reads pixels through this
// path; `pdfcer` reaches `Pixmap::encode_png` through it.
pub use tiny_skia;
// Re-export the core types the rendering surface is built around, so a
// consumer can name them, `DocumentView` included, through this crate alone.
#[doc(inline)]
pub use pdfcer_model::{PdfError, PdfVersion};

mod entry;
mod error;
mod limits;
mod limits_reached;
mod raster_choices;
mod render_limits;
pub use limits_reached::LimitsReached;
pub use render_limits::RenderLimits;
mod page_paint;
mod page_pool;
pub use page_pool::recycle_page_image;
mod region;
pub use entry::*;
pub use error::*;
pub use limits::*;
use page_paint::*;
pub use region::*;

// ---------------------------------------------------------------------------
// Shared image-codec test fixtures — declared HERE, at file scope, and NOT
// inside `mod tests` (see the paragraph marked )
// ---------------------------------------------------------------------------
//
// These three files live in `pdfcer-core` and are `#[cfg(test)]`-only there,
// so they are not reachable as a normal cross-crate path. `#[path]` loads
// each as a real module file, which is what lets it keep the `//!` module
// docs and the GENERATED-FILE banner it opens with — `include!` cannot,
// because an inner attribute has to be lexically first in a block and a
// macro expansion never is. That part of the original reasoning was right.
//
// WHAT WAS WRONG WAS THE PLACEMENT: these sat INSIDE the inline
// `mod tests` below, and that did not compile on Linux.
//
// `mod tests` is inline in `lib.rs`, so Rust resolves a `#[path]` written
// inside it relative to a phantom `src/tests/` directory that does not exist
// on disk. Windows collapses the `..` components lexically and never touches
// it; Linux resolves a path one component at a time and returns ENOENT on
// the missing directory. `src/tests/../../../pdfcer-core/...` is lexically
// correct and still fails to open.
//
// Measured on the public repository, 2026-08-09: SIX OF SIX CI RUNS RED,
// with `cargo test (windows-latest)` GREEN beside `cargo test
// (ubuntu-latest)`, `cargo clippy` and `cargo fmt --check` all failing on
// `couldn't read .../src/tests/../../../pdfcer-image-codec/src/fixtures.rs`.
// A green Windows job next to a red Linux one is this bug's signature, and
// that split is exactly why it survived every local run.
//
// At file scope the base directory is `src/`, which is real, so one `..`
// comes off each path and Linux can resolve them.
#[cfg(test)]
#[path = "../../pdfcer-image-codec/src/fixtures.rs"]
mod jpeg_fixtures;

#[cfg(test)]
#[path = "../../pdfcer-image-codec/src/fixtures_bilevel.rs"]
mod bilevel_fixtures;

#[cfg(test)]
#[path = "../../pdfcer-image-codec/src/fixtures_jpx.rs"]
mod jpx_fixtures;

#[cfg(all(test, feature = "jxl"))]
// Shared with the codec crate's tests; this crate uses only some of them.
#[allow(dead_code)]
#[path = "../../pdfcer-image-codec/src/fixtures_jxl.rs"]
mod jxl_fixtures;

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use pdfcer_model::object::ObjId;

    mod conformance;

    /// Assemble a classic (§7.5.4 cross-reference *table*) PDF from
    /// numbered object bodies and return its first page.
    ///
    /// `objects` must be numbered 1..=n contiguously, with object 1 the
    /// catalog — the xref section is generated from that assumption.
    /// Bodies are raw bytes so that image streams (which are binary by
    /// nature) can be built by the same helper as dictionaries.
    fn build_pdf(objects: &[(u32, Vec<u8>)]) -> (Document, Page) {
        let mut buf = b"%PDF-1.4\n".to_vec();
        let mut offsets: Vec<(u32, usize)> = Vec::new();
        for (num, body) in objects {
            offsets.push((*num, buf.len()));
            buf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            buf.extend_from_slice(body);
            buf.extend_from_slice(b"\nendobj\n");
        }
        let xref_at = buf.len();
        let size = objects.len() + 1;
        buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
        for num in 1..=objects.len() as u32 {
            let (_, off) = offsets.iter().find(|(n, _)| *n == num).unwrap();
            buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
        }
        buf.extend_from_slice(
            format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
                .as_bytes(),
        );
        let doc = Document::from_bytes(buf).unwrap();
        let page = pdfcer_model::page_tree::pages(&doc).unwrap().remove(0);
        (doc, page)
    }

    /// A stream object body: `<< dict_extra /Length N >> stream … endstream`.
    fn stream_object(dict_extra: &str, data: &[u8]) -> Vec<u8> {
        let mut out = format!("<< {dict_extra} /Length {} >>\nstream\n", data.len()).into_bytes();
        out.extend_from_slice(data);
        out.extend_from_slice(b"\nendstream");
        out
    }

    /// Build a one-page document whose content stream is `content`,
    /// with a 100×100 MediaBox (`page_extra` appends page attrs).
    fn doc_with_content(content: &str, page_extra: &str) -> (Document, Page) {
        doc_with_extra_objects(content, page_extra, &[])
    }

    /// As [`doc_with_content`], plus caller-supplied objects numbered
    /// from **5** upward (1–4 are catalog, page tree, page, contents).
    fn doc_with_extra_objects(
        content: &str,
        page_extra: &str,
        extra: &[(u32, Vec<u8>)],
    ) -> (Document, Page) {
        let mut objects: Vec<(u32, Vec<u8>)> = vec![
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 \
                  /MediaBox [0 0 100 100] /Resources << >> >>"
                    .to_vec(),
            ),
            (
                3,
                format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R {page_extra} >>")
                    .into_bytes(),
            ),
            (4, stream_object("", content.as_bytes())),
        ];
        objects.extend_from_slice(extra);
        build_pdf(&objects)
    }

    /// A one-page document with a single XObject resource named `/X1`
    /// (object 5) built from `xobj_dict` + `xobj_data`.
    fn doc_with_xobject(content: &str, xobj_dict: &str, xobj_data: &[u8]) -> (Document, Page) {
        doc_with_extra_objects(
            content,
            "/Resources << /XObject << /X1 5 0 R >> >>",
            &[(5, stream_object(xobj_dict, xobj_data))],
        )
    }

    /// Many tiny-BBox form stamps, each filling a huge rectangle through
    /// its BBox clip (the PDF Arena `forms_sellos` shape): rasterising
    /// only the clip's rows must change no byte, and must be fast.
    #[test]
    fn tiny_clip_stamps_paint_only_their_rows_byte_for_byte() {
        const N: usize = 2_000;
        let mut content = String::from("0 0 1 rg ");
        for i in 0..N {
            let (x, y) = ((i % 7) as f32 * 2.1 + 0.3, (i / 7) as f32 * 7.13 + 0.4);
            // Every fourth stamp rotated, so slanted edges cross the band.
            let (a, b) = if i % 4 == 0 { (0.8, 0.6) } else { (1.0, 0.0) };
            let form = if i % 3 == 0 { "X2" } else { "X1" };
            content.push_str(&format!("q {a} {b} {} {a} {x} {y} cm /{form} Do Q ", -b));
        }
        content.push_str("q 2 2 m 14 30 l 3 60 l W n 1 0 0 rg -500 -500 2000 4000 re f Q");
        let (doc, page) = doc_with_extra_objects(
            &content,
            "/MediaBox [0 0 16 2048] /Resources << /XObject << /X1 5 0 R /X2 6 0 R >> >>",
            &[
                (
                    5,
                    stream_object(
                        "/Type /XObject /Subtype /Form /BBox [0 0 1.6 2]",
                        b"-300 -300 600 600 re f",
                    ),
                ),
                // Slanted edges crossing the band's rows and the strip's sides.
                (
                    6,
                    stream_object(
                        "/Type /XObject /Subtype /Form /BBox [0 0 3 3]",
                        b"-4.3 -5.1 m 7.7 -3.9 l 1.3 8.9 l f",
                    ),
                ),
            ],
        );
        let start = std::time::Instant::now();
        let banded = render_page(&doc, &page, 2.0).unwrap().pixmap;
        let took = start.elapsed();
        crate::clip_band::DISABLED.with(|d| d.set(true));
        let whole = render_page(&doc, &page, 2.0);
        crate::clip_band::DISABLED.with(|d| d.set(false));
        assert!(
            banded.data() == whole.unwrap().pixmap.data(),
            "banding changed pixels"
        );
        // Bottom-left stamp (PDF y up, raster y down) is blue; a gap is white.
        assert_eq!(pixel(&banded, 6, 4093), (0, 0, 255));
        assert_eq!(pixel(&banded, 31, 4060), (255, 255, 255));
        assert!(took.as_secs() < 20, "banded render took {took:?}");
    }

    /// `cm` that maps the user-space unit square (§8.9.4) onto the whole
    /// 100×100 test page, so a 2×2 image's four samples land in the four
    /// 50×50 quadrants and can be asserted exactly.
    const FULL_PAGE_CM: &str = "100 0 0 100 0 0 cm";

    /// A one-page document with a `/Font` resource named `F1`, for the
    /// text tests. The page's OWN `/Resources` wins over the inherited
    /// empty one (§7.7.3.3), so this is a complete override.
    fn doc_with_font(content: &str, font_dict: &str) -> (Document, Page) {
        doc_with_content(
            content,
            &format!("/Resources << /Font << /F1 {font_dict} >> >>"),
        )
    }

    /// A non-embedded standard-14 Helvetica, the minimum legal font
    /// dictionary (§9.6.2.2: `/Widths` and `/FontDescriptor` are
    /// optional for the standard 14).
    const HELVETICA: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";

    /// The same, carrying an explicit width for `H` (code 72) so the
    /// advance tests do not depend on the AFM width tables, which live
    /// in `pdfcer-core` (decision 004 §7). `722` is Helvetica's real AFM
    /// advance for `H`.
    const HELVETICA_H_722: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
         /FirstChar 72 /LastChar 72 /Widths [722] >>";

    fn pixel(pm: &Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
        let p = pm.pixel(x, y).unwrap();
        (p.red(), p.green(), p.blue())
    }

    /// Bounding box `(min_x, min_y, max_x, max_y)` of every non-white
    /// pixel, or `None` if the page is blank.
    ///
    /// Glyph tests assert against ink EXTENTS rather than named pixels:
    /// a specific pixel's colour depends on the substitute face's exact
    /// outlines, but "the second glyph starts to the right of the
    /// first" and "doubling the matrix doubles the height" are
    /// properties of the text engine, not of the face.
    fn ink_bbox(pm: &Pixmap) -> Option<(u32, u32, u32, u32)> {
        let mut bbox: Option<(u32, u32, u32, u32)> = None;
        for y in 0..pm.height() {
            for x in 0..pm.width() {
                if pixel(pm, x, y) != (255, 255, 255) {
                    bbox = Some(match bbox {
                        None => (x, y, x, y),
                        Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                    });
                }
            }
        }
        bbox
    }

    #[test]
    fn filled_rectangle_lands_where_the_math_says() {
        // Fill the lower-left quadrant red. In device space (y-down)
        // that is the BOTTOM-left of the image.
        let (doc, page) = doc_with_content("1 0 0 rg 0 0 50 50 re f", "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.pixmap.width(), 100);
        // Inside the rect (device y 75 = user y 25):
        assert_eq!(pixel(&out.pixmap, 25, 75), (255, 0, 0));
        // Top-left quadrant is paper white:
        assert_eq!(pixel(&out.pixmap, 25, 25), (255, 255, 255));
        assert_eq!(out.diagnostics.unknown_ops, 0);
    }

    #[test]
    fn cm_premultiplies_translation_then_scale() {
        // `2 0 0 2 0 0 cm` then `1 0 0 1 10 0 cm`: the second cm's
        // translation happens in the ALREADY-SCALED space, so a rect
        // at x=0 lands at device x = 2·10 = 20, not 10 (§8.3.4 order).
        let (doc, page) =
            doc_with_content("2 0 0 2 0 0 cm 1 0 0 1 10 0 cm 0 0 0 rg 0 0 10 50 re f", "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 25, 95), (0, 0, 0)); // 20..40 black
        assert_eq!(pixel(&out.pixmap, 15, 95), (255, 255, 255)); // 10..20 white
    }

    #[test]
    fn q_restores_state() {
        let (doc, page) = doc_with_content("q 1 0 0 rg 0 0 10 10 re f Q 0 60 10 10 re f", "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        // First rect red; second painted AFTER Q restored black fill.
        assert_eq!(pixel(&out.pixmap, 5, 95), (255, 0, 0));
        assert_eq!(pixel(&out.pixmap, 5, 35), (0, 0, 0));
    }

    #[test]
    fn evenodd_vs_nonzero_ring() {
        // Two nested same-direction rects: nonzero fills both;
        // even-odd leaves the ring only (§8.5.3.3.2 / §8.5.3.3.3).
        let ring = "0 0 0 rg 10 10 80 80 re 30 30 40 40 re";
        let (doc, page) = doc_with_content(&format!("{ring} f*"), "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 50, 50), (255, 255, 255)); // hole
        assert_eq!(pixel(&out.pixmap, 15, 50), (0, 0, 0)); // ring

        let (doc, page) = doc_with_content(&format!("{ring} f"), "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 50, 50), (0, 0, 0)); // filled
    }

    #[test]
    fn deferred_clip_applies_after_paint() {
        // `re W n` sets the clip WITHOUT painting; the following
        // full-page fill is clipped to it (§8.5.4).
        let (doc, page) = doc_with_content("0 0 60 60 re W n 1 0 0 rg 0 0 100 100 re f", "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 30, 70), (255, 0, 0)); // inside
        assert_eq!(pixel(&out.pixmap, 80, 20), (255, 255, 255)); // outside
    }

    #[test]
    fn page_rotate_90_swaps_dimensions_and_turns_content() {
        // A rect hugging the LEFT edge hugs the TOP edge after 90° CW
        // display rotation (Table 30).
        let (doc, page) = doc_with_content("0 0 0 rg 0 0 10 100 re f", "/Rotate 90");
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!((out.pixmap.width(), out.pixmap.height()), (100, 100));
        assert_eq!(pixel(&out.pixmap, 50, 5), (0, 0, 0)); // top band
        assert_eq!(pixel(&out.pixmap, 50, 50), (255, 255, 255));
    }

    /// A region of a ROTATED page is still the crop of the rotated page.
    ///
    /// This test lives here, as a unit test over the in-memory
    /// [`doc_with_content`] helper, for a reason worth recording: **no fixture
    /// in `fixtures/synthetic/` carries a `/Rotate` key at all.** A companion
    /// integration test was written first, found nothing to load, and skipped
    /// — reporting success while testing nothing. The helper can set
    /// `/Rotate 90` directly, so the coverage is real here and unreachable
    /// there.
    ///
    /// What it pins: `render_page_region` maps all **four** corners of the
    /// requested region through the page CTM and takes their device-space
    /// bounding box. Mapping only two opposite corners is correct for an
    /// unrotated page and **silently transposed** at 90° and 270°, because
    /// those quarter-turns swap the axes. That defect would render the wrong
    /// part of a landscape scan while looking entirely plausible.
    #[test]
    fn a_region_of_a_rotated_page_is_the_crop_of_the_rotated_page() {
        // Same content and rotation as `page_rotate_90_swaps_dimensions...`:
        // a rect hugging the LEFT edge, which after 90° CW display rotation
        // hugs the TOP edge. The full page is 100x100 device px at scale 1.
        let (doc, page) = doc_with_content("0 0 0 rg 0 0 10 100 re f", "/Rotate 90");
        let full = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!((full.pixmap.width(), full.pixmap.height()), (100, 100));

        // The whole page as a region must reproduce the whole page exactly —
        // the strongest single statement available, since it exercises the
        // corner mapping under rotation and compares against a known-good
        // raster rather than against itself.
        let whole = pdfcer_model::page_tree::Rect::from_corners(0.0, 0.0, 100.0, 100.0);
        let got =
            render_page_region(&doc.view(), &page, 1.0, whole, &RenderOptions::default()).unwrap();
        assert_eq!(
            (got.pixmap.width(), got.pixmap.height()),
            (100, 100),
            "the region covering the whole rotated page must have the ROTATED \
             page's dimensions; a transposed mapping shows up here first"
        );
        assert_eq!(
            got.pixmap.data(),
            full.pixmap.data(),
            "and identical pixels — a two-corner mapping would transpose them"
        );

        // Now a genuine sub-region: the top-left quarter of the DEVICE image,
        // which under 90° CW comes from the page-space rect x∈[0,50], y∈[50,100].
        let quarter = pdfcer_model::page_tree::Rect::from_corners(0.0, 50.0, 50.0, 100.0);
        let tile = render_page_region(&doc.view(), &page, 1.0, quarter, &RenderOptions::default())
            .unwrap();
        assert_eq!((tile.pixmap.width(), tile.pixmap.height()), (50, 50));
        // The black band sits along the top of the rotated page, so this tile
        // is black at its top rows and white further down.
        assert_eq!(pixel(&tile.pixmap, 25, 5), (0, 0, 0), "top band present");
        assert_eq!(
            pixel(&tile.pixmap, 25, 45),
            (255, 255, 255),
            "and white below it"
        );
    }

    #[test]
    fn stroke_uses_stroke_color_and_width() {
        let (doc, page) = doc_with_content("0 0 1 RG 4 w 20 20 m 80 20 l S", "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        // Horizontal line at user y=20 (device y=80), blue, ~4 wide.
        assert_eq!(pixel(&out.pixmap, 50, 80), (0, 0, 255));
        assert_eq!(pixel(&out.pixmap, 50, 70), (255, 255, 255));
    }

    // ---------------------------------------------------------------
    // Text rendering (§9.3, §9.4; decision 004 §4.3)
    // ---------------------------------------------------------------

    #[test]
    fn std14_text_paints_and_discloses_the_substitution() {
        // A non-embedded standard-14 font: real glyphs get painted, and
        // rule R20 requires the operator to be able to tell they came
        // from a bundled face rather than the document's own program.
        let (doc, page) = doc_with_font("BT /F1 48 Tf 10 30 Td (Hi) Tj ET", HELVETICA);
        let out = render_page(&doc, &page, 1.0).unwrap();

        let bbox = ink_bbox(&out.pixmap).expect("text painted no pixels");
        // Ink sits above the baseline at user y=30 (device y=70) and to
        // the right of the pen at user x=10.
        assert!(bbox.0 >= 9, "ink starts left of the pen: {bbox:?}");
        assert!(bbox.3 <= 72, "ink falls below the baseline: {bbox:?}");

        assert_eq!(out.diagnostics.unknown_ops, 0);
        assert!(out.diagnostics.glyphs_substituted >= 2, "R20 must count");
        assert_eq!(out.diagnostics.substituted_fonts, vec!["Helvetica"]);
        assert_eq!(out.diagnostics.fonts_unsupported, 0);
    }

    #[test]
    fn tj_advances_the_pen_by_the_glyph_width() {
        // §9.4.4: tx = ((w0 − Tj/1000)·Tfs + Tc + Tw)·Th. With w0 =
        // 0.722, Tfs = 20 and everything else default, the second `H`
        // must start 14.44 user units right of the first.
        let one = render_page(
            &doc_with_font("BT /F1 20 Tf 5 40 Td (H) Tj ET", HELVETICA_H_722).0,
            &doc_with_font("BT /F1 20 Tf 5 40 Td (H) Tj ET", HELVETICA_H_722).1,
            1.0,
        )
        .unwrap();
        let (doc, page) = doc_with_font("BT /F1 20 Tf 5 40 Td (H) Tj (H) Tj ET", HELVETICA_H_722);
        let two = render_page(&doc, &page, 1.0).unwrap();

        let b1 = ink_bbox(&one.pixmap).unwrap();
        let b2 = ink_bbox(&two.pixmap).unwrap();
        // Same left edge: the first glyph is unmoved.
        assert_eq!(b1.0, b2.0, "first glyph moved: {b1:?} vs {b2:?}");
        // The second glyph's right edge is ~14.44 further right.
        let delta = i64::from(b2.2) - i64::from(b1.2);
        assert!(
            (12..=17).contains(&delta),
            "advance was {delta} px, expected ~14 ({b1:?} vs {b2:?})"
        );
    }

    #[test]
    fn std14_without_widths_uses_the_afm_metrics() {
        // §9.6.2.2: the standard 14 may omit `/Widths` entirely, in
        // which case the advances come from the AFM tables in
        // `pdfcer_fonts::fontdata` — keyed by GLYPH NAME, so this
        // exercises the whole encoding → name → width chain, not just
        // an array index. Helvetica's `H` is 722 either way, so the two
        // font dictionaries must render identically.
        let render = |font: &str| {
            let (doc, page) = doc_with_font("BT /F1 20 Tf 5 40 Td (H) Tj (H) Tj ET", font);
            let out = render_page(&doc, &page, 1.0).unwrap();
            ink_bbox(&out.pixmap).unwrap()
        };
        assert_eq!(render(HELVETICA), render(HELVETICA_H_722));
    }

    #[test]
    fn tj_array_numbers_are_subtracted_in_thousandths() {
        // Table 109: "This amount shall be SUBTRACTED from the current
        // horizontal coordinate… a positive adjustment has the effect
        // of moving the next glyph painted to the LEFT."
        let render = |content: &str| {
            let (doc, page) = doc_with_font(content, HELVETICA_H_722);
            let out = render_page(&doc, &page, 1.0).unwrap();
            ink_bbox(&out.pixmap).unwrap()
        };
        let plain = render("BT /F1 20 Tf 20 40 Td [(H) 0 (H)] TJ ET");
        let left = render("BT /F1 20 Tf 20 40 Td [(H) 500 (H)] TJ ET");
        let right = render("BT /F1 20 Tf 20 40 Td [(H) -500 (H)] TJ ET");

        // 500/1000 × 20 = 10 user units, positive → left.
        assert!(
            left.2 < plain.2 && plain.2 < right.2,
            "TJ sign wrong: left={left:?} plain={plain:?} right={right:?}"
        );
        let shift = i64::from(right.2) - i64::from(plain.2);
        assert!((8..=12).contains(&shift), "shift was {shift} px, want ~10");
    }

    #[test]
    fn render_mode_3_is_invisible_but_still_valid() {
        // Table 106 mode 3 — how OCR text layers are made invisible.
        // The page must stay blank AND the stream must not be treated
        // as broken.
        let (doc, page) = doc_with_font("BT /F1 48 Tf 3 Tr 10 30 Td (Hi) Tj ET", HELVETICA);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None, "mode 3 painted something");
        assert_eq!(out.diagnostics.unknown_ops, 0);
        assert_eq!(out.diagnostics.tolerated, 0);
        assert_eq!(out.diagnostics.glyphs_notdef, 0);
    }

    fn reveal(rgb: [u8; 3], only: bool) -> RenderOptions {
        RenderOptions::default()
            .with_invisible_text(Some(InvisibleTextPaint::new(rgb).with_only(only)))
    }

    fn count_rgb(pm: &Pixmap, rgb: (u8, u8, u8)) -> usize {
        (0..pm.height())
            .flat_map(|y| (0..pm.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(pm, x, y) == rgb && pm.pixel(x, y).unwrap().alpha() == 255)
            .count()
    }

    #[test]
    fn invisible_text_paints_in_the_given_colour_when_revealed() {
        let (doc, page) = doc_with_font("BT /F1 48 Tf 3 Tr 10 30 Td (Hi) Tj ET", HELVETICA);
        let out = render_page_with(&doc, &page, 1.0, &reveal([255, 0, 0], false)).unwrap();
        assert!(
            count_rgb(&out.pixmap, (255, 0, 0)) > 50,
            "mode 3 glyphs not revealed in red"
        );
        let plain = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(
            ink_bbox(&plain.pixmap),
            None,
            "the default must still paint nothing"
        );
    }

    #[test]
    fn revealed_mode_7_text_still_clips() {
        // Mode 7 adds the glyphs to the clip at `ET`; the blue fill after it
        // must land only inside them, revealed or not.
        let (doc, page) = doc_with_font(
            "BT /F1 48 Tf 7 Tr 10 30 Td (Hi) Tj ET 0 0 1 rg 0 0 100 100 re f",
            HELVETICA,
        );
        let out = render_page_with(&doc, &page, 1.0, &reveal([255, 0, 0], false)).unwrap();
        assert_eq!(
            pixel(&out.pixmap, 95, 5),
            (255, 255, 255),
            "the clip was lost"
        );
        assert!(
            count_rgb(&out.pixmap, (0, 0, 255)) > 50,
            "the clipped fill vanished"
        );
    }

    #[test]
    fn only_mode_paints_nothing_but_invisible_text_on_a_transparent_page() {
        let (doc, page) = doc_with_font(
            "0 1 0 rg 0 0 40 40 re f BT /F1 30 Tf 0 0 0 rg 10 60 Td (A) Tj 3 Tr 0 -40 Td (Hi) Tj ET",
            HELVETICA,
        );
        let out = render_page_with(&doc, &page, 1.0, &reveal([255, 0, 0], true)).unwrap();
        assert!(
            count_rgb(&out.pixmap, (255, 0, 0)) > 50,
            "the invisible text is missing"
        );
        assert_eq!(count_rgb(&out.pixmap, (0, 255, 0)), 0, "a path was painted");
        assert_eq!(
            count_rgb(&out.pixmap, (0, 0, 0)),
            0,
            "visible text was painted"
        );
        assert_eq!(
            out.pixmap.pixel(99, 0).unwrap().alpha(),
            0,
            "the backdrop is not transparent"
        );
        let both = render_page_with(&doc, &page, 1.0, &reveal([255, 0, 0], false)).unwrap();
        assert!(
            count_rgb(&both.pixmap, (0, 255, 0)) > 50,
            "without `only` the page is all there"
        );
    }

    #[test]
    fn a_revealed_type3_glyph_paints_in_the_given_colour() {
        let (doc, page) = doc_with_extra_objects(
            "BT /F1 40 Tf 3 Tr 10 10 Td (A) Tj ET",
            "/Resources << /Font << /F1 6 0 R >> >>",
            &[
                (
                    5,
                    stream_object("", b"1000 0 0 0 1000 1000 d1 0 0 1000 1000 re f"),
                ),
                (
                    6,
                    b"<< /Type /Font /Subtype /Type3 /FontMatrix [0.001 0 0 0.001 0 0] \
                      /FontBBox [0 0 1000 1000] /CharProcs << /a 5 0 R >> \
                      /Encoding << /Differences [65 /a] >> /FirstChar 65 /LastChar 65 \
                      /Widths [1000] >>"
                        .to_vec(),
                ),
            ],
        );
        assert_eq!(
            ink_bbox(&render_page(&doc, &page, 1.0).unwrap().pixmap),
            None
        );
        let out = render_page_with(&doc, &page, 1.0, &reveal([255, 0, 0], true)).unwrap();
        assert!(
            count_rgb(&out.pixmap, (255, 0, 0)) > 1000,
            "the Type 3 glyph was not revealed"
        );
    }

    #[test]
    fn tm_vertical_scale_scales_the_glyph() {
        // §9.4.4: Trm = [Tfs·Th, 0, 0, Tfs, 0, Ts] × Tm × CTM, so a Tm
        // with d = 2 doubles the painted glyph height. (Tm REPLACES the
        // text matrix — Table 108 — so no `Td` is needed.)
        let render = |m: &str| {
            let (doc, page) =
                doc_with_font(&format!("BT /F1 20 Tf {m} Tm (H) Tj ET"), HELVETICA_H_722);
            let out = render_page(&doc, &page, 1.0).unwrap();
            let b = ink_bbox(&out.pixmap).unwrap();
            b.3 - b.1 + 1
        };
        let single = render("1 0 0 1 10 20");
        let double = render("1 0 0 2 10 20");
        assert!(
            double >= single * 2 - 2 && double <= single * 2 + 2,
            "height {single} → {double}, expected ~2×"
        );
    }

    #[test]
    fn q_restores_the_text_state() {
        // §9.3: "the text state comprises those GRAPHICS STATE
        // parameters that only affect text" — so `Tf` (font AND size)
        // is saved by `q` and restored by `Q`, exactly like line width.
        let render = |content: &str| {
            let (doc, page) = doc_with_font(content, HELVETICA_H_722);
            let out = render_page(&doc, &page, 1.0).unwrap();
            let b = ink_bbox(&out.pixmap).unwrap();
            b.3 - b.1 + 1
        };
        // Baseline: 20 pt throughout.
        let small = render("BT /F1 20 Tf 10 20 Td (H) Tj ET");
        // A 60 pt `Tf` inside q…Q must NOT survive the `Q`.
        let restored = render("BT /F1 20 Tf q /F1 60 Tf Q 10 20 Td (H) Tj ET");
        // Control: without the `Q`, the glyph really is 3× taller —
        // proving the test can tell the difference.
        let big = render("BT /F1 20 Tf q /F1 60 Tf 10 20 Td (H) Tj ET");

        assert_eq!(small, restored, "Q did not restore Tfs");
        assert!(big > restored * 2, "control failed: {big} vs {restored}");
    }

    #[test]
    fn text_rendering_is_deterministic() {
        // Rule R19: same input → same pixels. Nothing in the text path
        // may consult the filesystem, the environment, or a hash-order
        // -dependent iteration.
        let (doc, page) = doc_with_font(
            "BT /F1 24 Tf 5 60 Td (Hello) Tj 0 -30 Td (World) Tj ET",
            HELVETICA,
        );
        let a = render_page(&doc, &page, 1.5).unwrap();
        let b = render_page(&doc, &page, 1.5).unwrap();
        assert_eq!(a.pixmap.data(), b.pixmap.data());
        assert!(ink_bbox(&a.pixmap).is_some());
    }

    #[test]
    fn showing_text_without_tf_is_skipped_not_guessed() {
        // §9.3 Table 105: `Tf` has NO initial value. Substituting a
        // font here would be "sneaky"; skipping + diagnosing is right.
        let (doc, page) = doc_with_font("BT 10 10 Td (Hi) Tj ET", HELVETICA);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None);
        assert!(out.diagnostics.tolerated >= 1);
        assert_eq!(out.diagnostics.unknown_ops, 0);
    }

    /// §9.6.6.3: a Type 3 font with an EMPTY encoding paints nothing —
    /// and is not thereby an unsupported font.
    ///
    /// This test asserted `fonts_unsupported == 1` until `Pass 126.0`,
    /// citing decision 004 §4.3's deferred list. That was correct for as
    /// long as Type 3 was deferred and became a claim about the renderer
    /// that the renderer contradicted — `R212`. It is rewritten rather
    /// than deleted, because the FILE it describes is interesting for a
    /// new reason.
    ///
    /// §9.6.6.3 makes a Type 3 font's code-to-name mapping "entirely
    /// defined by its `Encoding` entry", with no built-in encoding to
    /// fall back on and no meaningful `StandardEncoding` base (the
    /// `CharProcs` keys are arbitrary names). So an empty `/Encoding` is
    /// a font whose every code resolves to nothing — blank page, by the
    /// standard, not by a shortfall.
    ///
    /// The distinction is the whole point: `fonts_unsupported` means
    /// "pdfcer cannot render this font", and reporting it here would send
    /// an operator looking for a missing feature instead of a missing
    /// `/Differences` array.
    #[test]
    fn a_type3_font_with_an_empty_encoding_paints_nothing_and_is_not_unsupported() {
        let (doc, page) = doc_with_font(
            "BT /F1 24 Tf 10 10 Td (Hi) Tj ET",
            "<< /Type /Font /Subtype /Type3 /FontMatrix [0.001 0 0 0.001 0 0] \
             /CharProcs << >> /Encoding << >> >>",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None, "no code has a glyph name");
        assert_eq!(
            out.diagnostics.fonts_unsupported, 0,
            "the font loaded; it simply has no glyphs to show"
        );
        assert_eq!(
            out.diagnostics.type3_glyphs_missing, 2,
            "both codes of \"Hi\" must be reported as glyphs that do not exist"
        );
        assert_eq!(out.diagnostics.type3_glyph_procs_run, 0);
    }

    /// A Type 3 font missing Table 112's IRREDUCIBLE entries is still
    /// refused, and this is the pair that keeps the test above honest.
    ///
    /// Without it, "not unsupported" could be read as "pdfcer never
    /// refuses a Type 3 font", which would be a different and much worse
    /// property: a font with no `/CharProcs` has no glyph descriptions
    /// anywhere, and a font with no `/FontMatrix` has no mapping from
    /// glyph space to text space — guessing the conventional
    /// `[0.001 …]` would render a nonstandard font at a thousand times
    /// the wrong size.
    #[test]
    fn a_type3_font_without_charprocs_is_still_refused_by_name() {
        let (doc, page) = doc_with_font(
            "BT /F1 24 Tf 10 10 Td (Hi) Tj ET",
            "<< /Type /Font /Subtype /Type3 /FontMatrix [0.001 0 0 0.001 0 0] \
             /Encoding << >> >>",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None);
        assert_eq!(out.diagnostics.fonts_unsupported, 1);
        assert_eq!(
            out.diagnostics
                .fonts_unsupported_by_reason
                .get("Type3")
                .copied(),
            Some(1),
            "the refusal must be NAMED, not merely counted"
        );
    }

    #[test]
    fn non_identity_cmap_is_counted_unsupported() {
        // §9.7.5's predefined CJK CMaps are deferred WITH the licensing
        // check on Adobe's CMap resources (decision 004 §4.3).
        let (doc, page) = doc_with_font(
            "BT /F1 24 Tf 10 10 Td <0041> Tj ET",
            "<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /90ms-RKSJ-H \
             /DescendantFonts [] >>",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None);
        assert_eq!(out.diagnostics.fonts_unsupported, 1);
    }

    // ---------------------------------------------------------------
    // Operator-supplied fonts (decision 012) — the three trust levels,
    // the FontEnvironment.named seam, subset-tag/style resolution, and
    // the positions-from-/Widths invariant.
    // ---------------------------------------------------------------

    /// A non-embedded simple TrueType referencing `Calibri` (a font
    /// pdfcer does not bundle), with explicit `/Widths` so the pen advance
    /// is face-INDEPENDENT (decision 004 §3.6) and codes 72/73 = `H`/`I`.
    /// `/Flags 32` = Nonsymbolic, so the StandardEncoding arm resolves
    /// the two letters in any Latin substitute face.
    const CALIBRI_NONEMBEDDED: &str = "<< /Type /Font /Subtype /TrueType /BaseFont /Calibri \
         /FirstChar 72 /LastChar 73 /Widths [600 600] \
         /FontDescriptor << /Type /FontDescriptor /FontName /Calibri /Flags 32 >> >>";

    /// Render `content`/`font` with a caller-built [`FontEnvironment`].
    fn render_with_fonts(
        content: &str,
        font: &str,
        env: crate::font::FontEnvironment,
    ) -> RenderedPage {
        let (doc, page) = doc_with_font(content, font);
        let opts = RenderOptions {
            fonts: env,
            ..RenderOptions::default()
        };
        render_page_with(&doc, &page, 1.0, &opts).unwrap()
    }

    #[test]
    fn nonembedded_font_without_font_dir_is_bundled() {
        // The default (no supplied faces): a non-embedded Calibri draws
        // from a BUNDLED Base-14 face and is disclosed as such — never
        // as supplied, never as embedded (R63).
        let out = render_with_fonts(
            "BT /F1 40 Tf 5 40 Td (HI) Tj ET",
            CALIBRI_NONEMBEDDED,
            crate::font::FontEnvironment::bundled(),
        );
        assert!(ink_bbox(&out.pixmap).is_some(), "text must paint");
        assert!(out.diagnostics.glyphs_substituted >= 2, "bundled counted");
        assert_eq!(out.diagnostics.substituted_fonts, vec!["Calibri"]);
        assert_eq!(out.diagnostics.glyphs_supplied, 0, "nothing supplied");
        assert!(out.diagnostics.supplied_fonts.is_empty());
    }

    #[test]
    fn supplied_face_is_disclosed_as_supplied_not_bundled() {
        // A face registered under the exact /BaseFont name draws from the
        // SUPPLIED level (R63): counted in glyphs_supplied/supplied_fonts,
        // and glyphs_substituted stays zero — the two trust levels never
        // conflate.
        let mut env = crate::font::FontEnvironment::bundled();
        let serif = env
            .fallback(crate::font::FallbackKey::Serif)
            .expect("bundled serif present")
            .clone();
        env.insert_named("Calibri", serif);
        let out = render_with_fonts("BT /F1 40 Tf 5 40 Td (HI) Tj ET", CALIBRI_NONEMBEDDED, env);
        assert!(ink_bbox(&out.pixmap).is_some(), "text must paint");
        assert!(out.diagnostics.glyphs_supplied >= 2, "supplied counted");
        assert_eq!(out.diagnostics.supplied_fonts, vec!["Calibri"]);
        assert_eq!(
            out.diagnostics.glyphs_substituted, 0,
            "a supplied glyph is NEVER counted as bundled"
        );
        assert!(out.diagnostics.substituted_fonts.is_empty());
    }

    #[test]
    fn supplied_face_equal_to_bundled_is_byte_identical_proving_positions() {
        // The decision-004 §3.6 invariant, made airtight: register the
        // SAME face bytes the bundled fallback would use. The two rasters
        // are then BYTE-IDENTICAL — positions AND shapes — so the only
        // thing "supplying" a font changed is the disclosure (bundled →
        // supplied). Because positions come from /Widths, this is the
        // strongest possible statement of "positions are identical across
        // the two runs."
        // The widths are the fallback's own (H 722, I 278): a bundled
        // substitute is set to the font's /Widths, a supplied face is not.
        let font = CALIBRI_NONEMBEDDED.replace("[600 600]", "[722 278]");
        let bundled_out = render_with_fonts(
            "BT /F1 40 Tf 5 40 Td (HI) Tj ET",
            &font,
            crate::font::FontEnvironment::bundled(),
        );
        let mut env = crate::font::FontEnvironment::bundled();
        // What the bundled fallback for a nonsymbolic non-serif is: Sans.
        let same = env
            .fallback(crate::font::FallbackKey::Sans)
            .expect("bundled sans present")
            .clone();
        env.insert_named("Calibri", same);
        let supplied_out = render_with_fonts("BT /F1 40 Tf 5 40 Td (HI) Tj ET", &font, env);

        assert_eq!(
            bundled_out.pixmap.data(),
            supplied_out.pixmap.data(),
            "supplying the same face as the fallback must not move a single pixel"
        );
        // …but the disclosure flipped from bundled to supplied.
        assert!(bundled_out.diagnostics.glyphs_substituted >= 2);
        assert_eq!(bundled_out.diagnostics.glyphs_supplied, 0);
        assert!(supplied_out.diagnostics.glyphs_supplied >= 2);
        assert_eq!(supplied_out.diagnostics.glyphs_substituted, 0);
    }

    #[test]
    fn supplied_face_advance_matches_bundled_from_widths() {
        // Positions-from-/Widths across DIFFERENT faces: the pen advance
        // between two identical glyphs equals the /Widths value regardless
        // of which face draws. Measure the advance as (two-glyph right
        // edge − one-glyph right edge) within each face — LSB cancels
        // because it is the same letter in the same face — and assert the
        // bundled and supplied advances agree.
        let advance = |env_builder: &dyn Fn() -> crate::font::FontEnvironment| {
            let one = render_with_fonts(
                "BT /F1 40 Tf 5 40 Td (H) Tj ET",
                CALIBRI_NONEMBEDDED,
                env_builder(),
            );
            let two = render_with_fonts(
                "BT /F1 40 Tf 5 40 Td (H) Tj (H) Tj ET",
                CALIBRI_NONEMBEDDED,
                env_builder(),
            );
            let b1 = ink_bbox(&one.pixmap).unwrap();
            let b2 = ink_bbox(&two.pixmap).unwrap();
            i64::from(b2.2) - i64::from(b1.2)
        };
        let bundled = advance(&crate::font::FontEnvironment::bundled);
        let supplied = advance(&|| {
            let mut env = crate::font::FontEnvironment::bundled();
            let serif = env
                .fallback(crate::font::FallbackKey::Serif)
                .unwrap()
                .clone();
            env.insert_named("Calibri", serif);
            env
        });
        // /Widths[600] at 40pt = 24 user units ≈ 24 px. The advance must
        // be the SAME for both faces (positions from /Widths, not shapes).
        assert_eq!(
            bundled, supplied,
            "advance differed by face: bundled={bundled} supplied={supplied}"
        );
    }

    #[test]
    fn supplied_face_matches_through_subset_tag() {
        // decision 012's one behavioral subtlety: a supplied `Calibri`
        // must match a document's subset-tagged `ABCDEF+Calibri`, via the
        // strip_subset_tag retry in substitute_face.
        let tagged = "<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Calibri \
             /FirstChar 72 /LastChar 73 /Widths [600 600] \
             /FontDescriptor << /Type /FontDescriptor /FontName /ABCDEF+Calibri /Flags 32 >> >>";
        let mut env = crate::font::FontEnvironment::bundled();
        let serif = env
            .fallback(crate::font::FallbackKey::Serif)
            .unwrap()
            .clone();
        env.insert_named("Calibri", serif);
        let out = render_with_fonts("BT /F1 40 Tf 5 40 Td (HI) Tj ET", tagged, env);
        assert!(
            out.diagnostics.glyphs_supplied >= 2,
            "subset tag must match"
        );
        // The name disclosed is the verbatim /BaseFont (subset tag and
        // all) — that is what the operator sees in the document.
        assert_eq!(out.diagnostics.supplied_fonts, vec!["ABCDEF+Calibri"]);
        assert_eq!(out.diagnostics.glyphs_substituted, 0);
    }

    #[test]
    fn unmatched_variant_falls_to_bundled_and_is_disclosed() {
        // A supplied `Calibri` does NOT cover a document's `Consolas`:
        // the render falls to a bundled face and discloses BUNDLED, never
        // silently borrowing the wrong supplied face (fuzzy-never-sneaky).
        let consolas = "<< /Type /Font /Subtype /TrueType /BaseFont /Consolas \
             /FirstChar 72 /LastChar 73 /Widths [600 600] \
             /FontDescriptor << /Type /FontDescriptor /FontName /Consolas /Flags 32 >> >>";
        let mut env = crate::font::FontEnvironment::bundled();
        let serif = env
            .fallback(crate::font::FallbackKey::Serif)
            .unwrap()
            .clone();
        env.insert_named("Calibri", serif);
        let out = render_with_fonts("BT /F1 40 Tf 5 40 Td (HI) Tj ET", consolas, env);
        assert!(out.diagnostics.glyphs_substituted >= 2, "bundled fallback");
        assert_eq!(out.diagnostics.substituted_fonts, vec!["Consolas"]);
        assert_eq!(out.diagnostics.glyphs_supplied, 0);
    }

    /// A Type0 / Identity-H font with no program: `/ToUnicode` maps code
    /// `<0041>` to `A`, `<0042>` to nothing the face has.
    fn nonembedded_composite(to_unicode: &[u8], content: &str) -> (Document, Page) {
        doc_with_extra_objects(
            content,
            "/Resources << /Font << /F1 6 0 R >> >>",
            &[
                (
                    6,
                    b"<< /Type /Font /Subtype /Type0 /BaseFont /Arial-Identity-H \
                      /Encoding /Identity-H /DescendantFonts [5 0 R] /ToUnicode 7 0 R >>"
                        .to_vec(),
                ),
                (
                    5,
                    b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Arial \
                      /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
                      /FontDescriptor << /Type /FontDescriptor /FontName /Arial /Flags 32 >> \
                      /DW 1000 >>"
                        .to_vec(),
                ),
                (7, stream_object("", to_unicode)),
            ],
        )
    }

    const TO_UNICODE_A: &[u8] = b"begincmap 1 begincodespacerange <0000> <FFFF> \
        endcodespacerange 2 beginbfchar <0041> <0041> <0042> <E000> endbfchar endcmap";

    #[test]
    fn nonembedded_composite_with_tounicode_draws_through_a_substitute() {
        let (doc, page) = nonembedded_composite(TO_UNICODE_A, "BT /F1 48 Tf 10 30 Td <0041> Tj ET");
        let out = render_page_with(&doc, &page, 1.0, &RenderOptions::default()).unwrap();
        assert!(ink_bbox(&out.pixmap).is_some(), "the A must paint");
        assert_eq!(out.diagnostics.fonts_unsupported, 0);
        assert_eq!(out.diagnostics.glyphs_notdef, 0);
        assert_eq!(out.diagnostics.substituted_fonts, vec!["Arial-Identity-H"]);
        assert!(
            out.diagnostics
                .sample_ops
                .iter()
                .any(|s| s.contains("Tf(composite font drawn via ToUnicode)")),
            "{:?}",
            out.diagnostics.sample_ops
        );
    }

    #[test]
    fn a_cid_with_no_substitute_glyph_is_not_guessed() {
        // <0042> maps to a private-use character no bundled face has: the
        // font loads (the A is reachable) but that CID draws no ink.
        let (doc, page) = nonembedded_composite(TO_UNICODE_A, "BT /F1 48 Tf 10 30 Td <0042> Tj ET");
        let out = render_page_with(&doc, &page, 1.0, &RenderOptions::default()).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None);
        assert_eq!(out.diagnostics.fonts_unsupported, 0);
        assert_eq!(out.diagnostics.glyphs_notdef, 1);
    }

    #[test]
    fn a_cid_inside_the_substitute_table_but_unmapped_counts_as_notdef() {
        // CID 0x40 lies inside the table built for 0x41, so its entry is 0:
        // the face lacks it, and the missing glyph is counted, not hidden.
        let (doc, page) = nonembedded_composite(TO_UNICODE_A, "BT /F1 48 Tf 10 30 Td <0040> Tj ET");
        let out = render_page_with(&doc, &page, 1.0, &RenderOptions::default()).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None);
        assert_eq!(out.diagnostics.glyphs_notdef, 1);
    }

    #[test]
    fn a_tounicode_reaching_no_glyph_keeps_the_hard_skip() {
        let only_pua = b"begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange \
            1 beginbfchar <0042> <E000> endbfchar endcmap";
        let (doc, page) = nonembedded_composite(only_pua, "BT /F1 48 Tf 10 30 Td <0042> Tj ET");
        let out = render_page_with(&doc, &page, 1.0, &RenderOptions::default()).unwrap();
        assert_eq!(out.diagnostics.fonts_unsupported, 1);
        assert!(out.diagnostics.substituted_fonts.is_empty());
    }

    /// A Type0 font with no program and no `ToUnicode`, encoded by the
    /// predefined CMap `encoding`, whose descendant is Adobe-Japan1.
    fn nonembedded_japan1(encoding: &str, content: &str) -> (Document, Page) {
        let type0 = format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /Ryumin-Light /Encoding /{encoding} \
             /DescendantFonts [5 0 R] >>"
        );
        doc_with_extra_objects(
            content,
            "/Resources << /Font << /F1 6 0 R >> >>",
            &[
                (6, type0.into_bytes()),
                (
                    5,
                    b"<< /Type /Font /Subtype /CIDFontType0 /BaseFont /Ryumin-Light \
                      /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> \
                      /FontDescriptor << /Type /FontDescriptor /FontName /Ryumin-Light /Flags 4 >> \
                      /DW 1000 >>"
                        .to_vec(),
                ),
            ],
        )
    }

    /// The bundled serif face, offered as the shell's Japanese face.
    fn japan1_env() -> crate::font::FontEnvironment {
        let mut env = crate::font::FontEnvironment::bundled();
        let face = env
            .fallback(crate::font::FallbackKey::Serif)
            .unwrap()
            .clone();
        env.insert_cjk(
            crate::font::CidCollection::Japan1,
            crate::font::CjkFace::new("Test Mincho", face),
        );
        env
    }

    fn render_opts(content: (Document, Page), env: crate::font::FontEnvironment) -> RenderedPage {
        let opts = RenderOptions {
            fonts: env,
            ..RenderOptions::default()
        };
        render_page_with(&content.0, &content.1, 1.0, &opts).unwrap()
    }

    #[test]
    fn predefined_sjis_cmap_draws_through_the_supplied_cjk_face() {
        let doc = nonembedded_japan1("90ms-RKSJ-H", "BT /F1 48 Tf 10 30 Td (A) Tj ET");
        let out = render_opts(doc, japan1_env());
        assert!(ink_bbox(&out.pixmap).is_some(), "the A must paint");
        assert_eq!(out.diagnostics.fonts_unsupported, 0);
        assert_eq!(
            out.diagnostics.supplied_fonts,
            vec!["Ryumin-Light -> Test Mincho"]
        );
        assert!(out.diagnostics.substituted_fonts.is_empty());
        assert!(
            out.diagnostics
                .sample_ops
                .iter()
                .any(|s| s.contains("Tf(CJK font drawn with substitute Test Mincho)")),
            "{:?}",
            out.diagnostics.sample_ops
        );
    }

    #[test]
    fn predefined_utf16_cmap_maps_through_the_collection() {
        let doc = nonembedded_japan1("UniJIS-UTF16-H", "BT /F1 48 Tf 10 30 Td <0041> Tj ET");
        let out = render_opts(doc, japan1_env());
        assert!(ink_bbox(&out.pixmap).is_some(), "the A must paint");
        assert_eq!(out.diagnostics.glyphs_notdef, 0);
    }

    #[test]
    fn a_character_the_cjk_face_lacks_is_counted_missing() {
        // Shift-JIS 82A0 is HIRAGANA LETTER A, which the Latin test face lacks.
        let doc = nonembedded_japan1("90ms-RKSJ-H", "BT /F1 48 Tf 10 30 Td <82A0> Tj ET");
        let out = render_opts(doc, japan1_env());
        assert_eq!(ink_bbox(&out.pixmap), None);
        assert_eq!(out.diagnostics.fonts_unsupported, 0);
        assert_eq!(out.diagnostics.glyphs_missing_from_substitute, 1);
    }

    #[test]
    fn without_a_cjk_face_the_latin_floor_draws_and_is_disclosed() {
        let doc = nonembedded_japan1("90ms-RKSJ-H", "BT /F1 48 Tf 10 30 Td (A) Tj ET");
        let out = render_opts(doc, crate::font::FontEnvironment::bundled());
        assert!(ink_bbox(&out.pixmap).is_some(), "the A must paint");
        assert_eq!(out.diagnostics.substituted_fonts, vec!["Ryumin-Light"]);
    }

    #[test]
    fn composite_nonembedded_without_tounicode_stays_a_hard_skip_even_with_font_dir() {
        // Decision 012 FF2 substitutes a composite font only through its
        // ToUnicode; with none (R64), registering a face under the font's
        // name changes nothing — it still returns CompositeNotEmbedded.
        let mut env = crate::font::FontEnvironment::bundled();
        let serif = env
            .fallback(crate::font::FallbackKey::Serif)
            .unwrap()
            .clone();
        env.insert_named("X", serif);
        // A Type0/Identity-H whose descendant CIDFontType2 has NO embedded
        // program — the CompositeNotEmbedded hard skip.
        let (doc, page) = doc_with_extra_objects(
            "BT /F1 24 Tf 10 10 Td <0041> Tj ET",
            "/Resources << /Font << /F1 6 0 R >> >>",
            &[
                (
                    6,
                    b"<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /Identity-H \
                      /DescendantFonts [5 0 R] >>"
                        .to_vec(),
                ),
                (
                    5,
                    b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /X \
                      /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
                      /FontDescriptor << /Type /FontDescriptor /FontName /X /Flags 4 >> >>"
                        .to_vec(),
                ),
            ],
        );
        let opts = RenderOptions {
            fonts: env,
            ..RenderOptions::default()
        };
        let out = render_page_with(&doc, &page, 1.0, &opts).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None, "composite must not paint");
        assert_eq!(out.diagnostics.fonts_unsupported, 1);
        assert_eq!(
            out.diagnostics
                .fonts_unsupported_by_reason
                .get("CompositeNotEmbedded")
                .copied()
                .unwrap_or(0),
            1
        );
        assert_eq!(out.diagnostics.glyphs_supplied, 0);
    }

    #[test]
    fn render_is_font_dir_independent_for_unreferenced_supplied_faces() {
        // R64: the bundled determinism gate is not perturbed by supplied
        // faces the page does not reference. A page drawn with an embedded
        // font (or a bundled substitute) renders BYTE-IDENTICALLY whether
        // or not an unrelated supplied face is present in the environment
        // — so an ambient font-dir config can never move the R59 gate.
        let base = render_with_fonts(
            "BT /F1 40 Tf 5 40 Td (HI) Tj ET",
            HELVETICA,
            crate::font::FontEnvironment::bundled(),
        );
        let mut env = crate::font::FontEnvironment::bundled();
        let serif = env
            .fallback(crate::font::FallbackKey::Serif)
            .unwrap()
            .clone();
        // A supplied face the page never names.
        env.insert_named("Consolas", serif.clone());
        env.insert_named("Calibri", serif);
        let with_unrelated = render_with_fonts("BT /F1 40 Tf 5 40 Td (HI) Tj ET", HELVETICA, env);
        assert_eq!(
            base.pixmap.data(),
            with_unrelated.pixmap.data(),
            "an unreferenced supplied face changed the render — R64 broken"
        );
        assert_eq!(with_unrelated.diagnostics.glyphs_supplied, 0);
    }

    // ---------------------------------------------------------------
    // Form XObjects (§8.10, Table 95)
    // ---------------------------------------------------------------

    /// A form XObject dictionary with the given extra entries.
    fn form_dict(extra: &str) -> String {
        format!("/Type /XObject /Subtype /Form {extra}")
    }

    #[test]
    fn form_xobject_matrix_maps_form_space_into_user_space() {
        // §8.10: "the Matrix entry shall specify the mapping from form
        // space to the current user space." The form paints a 20×20
        // square at ITS origin; the matrix translates it to (50, 60).
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            &form_dict("/BBox [0 0 100 100] /Matrix [1 0 0 1 50 60] /Resources << >>"),
            b"0 0 0 rg 0 0 20 20 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        // User (55, 65) → device (55, 35).
        assert_eq!(pixel(&out.pixmap, 55, 35), (0, 0, 0));
        // Where the square would be WITHOUT the matrix: paper.
        assert_eq!(pixel(&out.pixmap, 5, 95), (255, 255, 255));
        assert_eq!(out.diagnostics.forms_rendered, 1);
        assert_eq!(out.diagnostics.deferred_ops, 0, "Do is no longer deferred");
    }

    #[test]
    fn deep_zoom_places_content_from_a_large_page_coordinate() {
        // THE REGRESSION TEST FOR `Mat64`, and it is written as a
        // PLACEMENT assertion rather than a matrix one on purpose: the
        // defect it guards never produced a wrong-looking matrix, it
        // produced a correct-looking one whose translation was rounded to
        // the nearest 512 device pixels, and the only visible symptom was
        // content sitting somewhere else.
        //
        // The fixture is the shape that broke: a form placed by a `cm`
        // carrying a PAGE COORDINATE, holding geometry whose own
        // coordinates are small, viewed as a tiny region at a scale where
        // `f32` cannot hold the intermediate product. Before `Pass 74.7`
        // the black square landed off-canvas and the render came back
        // blank.
        let (doc, page) = doc_with_xobject(
            // 1 unit of form space = 2e-8 pt, placed at (90, 90) -- so the
            // form's 1000x1000 box is 2e-5 pt across, about 7 nanometres.
            "q 0.00000002 0 0 0.00000002 90 90 cm /X1 Do Q",
            &form_dict("/BBox [0 0 1000 1000] /Resources << >>"),
            b"0 0 0 rg 200 200 600 600 re f",
        );

        // A 2e-5 pt window on the form at 2e7 device pixels per point:
        // 400 x 400 px. The intermediate product is 90 * 2e7 = 1.8e9,
        // where `f32`'s spacing is **128 pixels** -- a third of the
        // viewport -- and the region origin is another number of the same
        // size, so the cancellation is the whole game.
        //
        // THE SCALE IS 19 999 993, NOT 20 000 000, AND THAT IS NOT
        // FUSSINESS. The first draft used round numbers and the test
        // passed against a deliberately sabotaged build -- because
        // `90 * 2e7 = 1.8e9` is exactly representable in `f32` (it is
        // 14 062 500 x 2^7), so the two large operands cancelled
        // perfectly and `f32` got the right answer for the wrong reason.
        // A cancellation only loses precision when the operands are large
        // and merely NEARLY equal. Adjusting these constants without
        // re-running the sabotage check is how this test becomes
        // decorative.
        //
        // With the scale as written: `90 * 19 999 993 = 1 799 999 370`,
        // which is not a multiple of 128, so `f32` must round it -- and
        // 128 device pixels is a third of this 400 px viewport.
        let region = pdfcer_model::page_tree::Rect {
            llx: 90.0,
            lly: 90.0,
            urx: 90.000_02,
            ury: 90.000_02,
        };
        let out = render_page_region(
            &doc.view(),
            &page,
            19_999_993.0,
            region,
            &RenderOptions::default(),
        )
        .unwrap();

        assert_eq!(
            out.diagnostics.forms_rendered, 1,
            "the form must not be culled"
        );

        // MEASURE THE SQUARE'S EDGES, do not sample a few points.
        //
        // The first version asserted "black at 45%, white at 5%" and
        // passed against a build with **half** the fix removed, because
        // that half leaves ~10 px of error and 10 px does not flip a
        // sample taken 160 px from the edge. A placement test whose
        // tolerance is a third of the picture is a test of almost
        // nothing.
        //
        // The square is form-space [200,800] of a [0,1000] box, and the
        // region is exactly that box -- so its edges must land at 20 % and
        // 80 % of the viewport, and the tolerance is THREE PIXELS.
        let (w, h) = (out.pixmap.width(), out.pixmap.height());
        assert!(
            w >= 200 && h >= 200,
            "expected a real viewport, got {w}x{h}"
        );

        let black_at = |x: u32, y: u32| pixel(&out.pixmap, x, y) == (0, 0, 0);
        let row = h / 2;
        let col = w / 2;
        let left = (0..w).find(|&x| black_at(x, row));
        let right = (0..w).rev().find(|&x| black_at(x, row));
        let top = (0..h).find(|&y| black_at(col, y));
        let bottom = (0..h).rev().find(|&y| black_at(col, y));

        #[allow(clippy::cast_precision_loss)]
        let (wf, hf) = (w as f32, h as f32);
        for (got, want, what) in [
            (left, 0.20 * wf, "left edge"),
            (right, 0.80 * wf, "right edge"),
            (top, 0.20 * hf, "top edge"),
            (bottom, 0.80 * hf, "bottom edge"),
        ] {
            let Some(got) = got else {
                panic!(
                    "{what}: no black pixel found at all -- the square is off canvas, which is what an f32 translation at this magnitude does"
                );
            };
            #[allow(clippy::cast_precision_loss)]
            let delta = (got as f32 - want).abs();
            assert!(
                delta <= 3.0,
                "{what}: found at {got}, expected {want} (off by {delta} px). The square is misplaced, which is the symptom of composing this CTM in f32."
            );
        }
    }

    #[test]
    fn deep_zoom_keeps_a_feature_smaller_than_an_f32_step_at_a_page_coordinate() {
        // `Pass 74.7`'s SECOND algorithm, and the case the first one
        // cannot reach. Here the damage is done before any matrix is
        // involved: an `f32` near `x = 90` has a spacing of 7.6e-6, so a
        // rectangle 8e-6 wide -- about one representable step -- is
        // already destroyed by the time the operands are narrowed. No
        // amount of precision in the CTM recovers it.
        //
        // The remedy is to build the path RELATIVE TO ITS OWN FIRST
        // POINT, in `f64`, so what reaches `tiny_skia` is a set of small
        // differences rather than a set of nearly-equal large numbers.
        //
        // Note what is NOT being asserted: that the rectangle is in the
        // right PLACE. That is the first algorithm's job and its own test
        // covers it. This one asserts the rectangle still has a SIZE.
        let (doc, page) =
            doc_with_content("0 0 0 rg 90.000002 90.000002 0.000008 0.000008 re f", "");

        let region = pdfcer_model::page_tree::Rect {
            llx: 90.0,
            lly: 90.0,
            urx: 90.000_02,
            ury: 90.000_02,
        };
        let out = render_page_region(
            &doc.view(),
            &page,
            20_000_000.0,
            region,
            &RenderOptions::default(),
        )
        .unwrap();

        // 8e-6 pt at 2e7 px/pt = 160 px.
        let (w, h) = (out.pixmap.width(), out.pixmap.height());
        // Scanned over the WHOLE raster rather than one row: the
        // rectangle sits in a corner of this viewport, and the first
        // version sampled the middle row, which lands exactly on its
        // edge. A test that depends on where you happened to look is a
        // test of where you happened to look.
        let black_at = |x: u32, y: u32| pixel(&out.pixmap, x, y) == (0, 0, 0);
        let xs: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| black_at(x, y))).collect();
        assert!(
            !xs.is_empty(),
            "the rectangle vanished entirely -- which is what happens when both of its x coordinates round to the same f32"
        );
        #[allow(clippy::cast_precision_loss)]
        let width = (xs[xs.len() - 1] - xs[0] + 1) as f32;
        assert!(
            (width - 160.0).abs() <= 3.0,
            "expected a 160 px rectangle, measured {width} px. Anything much narrower means the two page coordinates collapsed onto the same f32 step; anything much wider means they landed on different ones and the size is an artefact of the rounding rather than the document."
        );
    }

    #[test]
    fn form_whose_bbox_misses_the_canvas_is_culled_not_executed() {
        // The cull in `do_form` is an OPTIMISATION that must not be
        // observable in the raster, so this test asserts both halves:
        // the form is counted as culled rather than rendered, AND the
        // page is byte-identical to the same page with no `Do` at all.
        //
        // §8.10.1 makes `/BBox` a clip on the form's contents, so a form
        // painting far outside its own box paints nothing wherever the
        // box lands. Here the box is translated a page-width away, so it
        // cannot touch a pixel and skipping the whole stream is exact.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            &form_dict("/BBox [0 0 10 10] /Matrix [1 0 0 1 900 900] /Resources << >>"),
            b"0 0 0 rg 0 0 100 100 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.forms_culled, 1, "off-canvas form culled");
        assert_eq!(
            out.diagnostics.forms_rendered, 0,
            "a culled form is not a rendered form; conflating the two is \
             how a slow render reports as a fast one"
        );

        // The byte-identity half. Rendered against the same page with the
        // `Do` removed entirely — if the cull ever became approximate,
        // this is the assertion that would catch it.
        let (doc2, page2) = doc_with_xobject(
            " ",
            &form_dict("/BBox [0 0 10 10] /Resources << >>"),
            b"0 0 0 rg 0 0 100 100 re f",
        );
        let bare = render_page(&doc2, &page2, 1.0).unwrap();
        assert_eq!(
            out.pixmap.data(),
            bare.pixmap.data(),
            "culling must be invisible in the raster"
        );
    }

    #[test]
    fn an_image_drawn_again_at_the_same_scale_is_decoded_once() {
        // A form drawing one image many times decoded it on every `Do`;
        // the render-wide memo keys on the transform's linear part, so a
        // translated copy reuses the decode and a rescaled one does not.
        let img = image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8");
        let data: &[u8] = &[0x00, 0xFF, 0xFF, 0x40];
        let content = "q 20 0 0 20 10 10 cm /X1 Do Q q 20 0 0 20 60 10 cm /X1 Do Q \
                       q 30 0 0 30 10 60 cm /X1 Do Q";
        let (doc, page) = doc_with_xobject(content, &img, data);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 3);
        assert_eq!(out.diagnostics.images_reused, 1, "only the translated copy");
        for (x, y) in [(2, 2), (17, 2), (2, 17), (17, 17)] {
            assert_eq!(
                out.pixmap.pixel(10 + x, 70 + y),
                out.pixmap.pixel(60 + x, 70 + y),
                "the reused copy paints as the decoded one at ({x}, {y})"
            );
        }
    }

    #[test]
    fn image_whose_unit_square_misses_the_canvas_is_culled_not_decoded() {
        // `Pass 300.0` — the IMAGE half of the gate above, which
        // shipped missing for as long as the form half existed.
        //
        // Deliberately written as a near-copy of
        // `form_whose_bbox_misses_the_canvas_is_culled_not_executed`,
        // because the two are the same claim about two shapes and a
        // reader should be able to diff them. §8.10.1 makes a form's
        // `/BBox` a clip; §8.9.5.2 puts an image in the unit square of
        // image space. Either way the operator paints inside a known
        // rectangle and nowhere else, so a rectangle that misses the
        // canvas cannot tint a pixel and skipping the whole `Do` is
        // EXACT rather than approximate.
        //
        // What the missing gate cost, measured on the operator's Toronto
        // street map: rendering a 400 × 200 px region culled 6,145 of
        // 6,174 forms and **1 of 1,183 images**, and peak memory was
        // identical for that region and for the whole page — because
        // every image in the document was still being decoded to paint a
        // postage stamp.
        //
        // Three halves, and the third is the one that keeps this honest:
        // a gate that culls EVERYTHING also passes the first two.
        let img = image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8");
        let data: &[u8] = &[0x00, 0xFF, 0xFF, 0x40];

        // (1) Off-canvas: culled, not rendered. The page is 100 × 100 and
        // the unit square is mapped to 900..910, a page-width away.
        let (doc, page) = doc_with_xobject("q 10 0 0 10 900 900 cm /X1 Do Q", &img, data);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_culled, 1, "off-canvas image culled");
        assert_eq!(
            out.diagnostics.images_rendered, 0,
            "a culled image is not a rendered image; conflating the two is \
             how a render that skipped the decode reports as one that did it"
        );

        // (2) The byte-identity half, against the same page with the `Do`
        // removed entirely. If the cull ever became approximate — a
        // margin lost, the probe narrowed to f32 in the wrong place —
        // this is the assertion that catches it.
        let (doc2, page2) = doc_with_xobject("q 10 0 0 10 900 900 cm Q", &img, data);
        let bare = render_page(&doc2, &page2, 1.0).unwrap();
        assert_eq!(
            out.pixmap.data(),
            bare.pixmap.data(),
            "culling must be invisible in the raster"
        );

        // (3) THE NEGATIVE HALF. An image ON the canvas must still be
        // drawn — without this, `images_culled += 1; return;` on every
        // image would satisfy everything above while rendering a blank
        // page, which is the shape of the failure this gate could
        // plausibly have.
        let (doc3, page3) = doc_with_xobject(&format!("q {FULL_PAGE_CM} /X1 Do Q"), &img, data);
        let on = render_page(&doc3, &page3, 1.0).unwrap();
        assert_eq!(
            on.diagnostics.images_culled, 0,
            "an image covering the whole page must NOT be culled"
        );
        assert_eq!(on.diagnostics.images_rendered, 1);
        assert_eq!(
            pixel(&on.pixmap, 25, 25),
            (0, 0, 0),
            "and it must actually have painted its samples"
        );
    }

    #[test]
    fn image_outside_the_clip_in_force_is_culled() {
        // The clip half of the same gate (`Pass 300.0`). The image is
        // comfortably ON the canvas, so only the `clip_bbox`
        // intersection can reject it — this is the arm that a
        // canvas-only test leaves unexercised, and the arm that pays on
        // a zoomed region, where the viewport IS a clip.
        //
        // The soft-mask guard is why the intersection is conditional:
        // while a mask is in force `clip_bbox` is not the whole truth
        // about what can be painted, so the clip half is skipped and the
        // canvas half — which needs no guard, since an image off the
        // canvas paints nothing whatever the mask says — still applies.
        let img = image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8");
        let data: &[u8] = &[0x00, 0xFF, 0xFF, 0x40];

        let (doc, page) =
            doc_with_xobject("q 0 0 10 10 re W n 20 0 0 20 60 60 cm /X1 Do Q", &img, data);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(
            out.diagnostics.images_culled, 1,
            "an image at 60..80 under a 0..10 clip cannot paint a pixel"
        );
        assert_eq!(out.diagnostics.images_rendered, 0);

        // The same image under a clip it OVERLAPS is rendered, so this
        // is not simply asserting that any clip culls.
        let (doc2, page2) = doc_with_xobject(
            "q 50 50 40 40 re W n 20 0 0 20 60 60 cm /X1 Do Q",
            &img,
            data,
        );
        let on = render_page(&doc2, &page2, 1.0).unwrap();
        assert_eq!(on.diagnostics.images_culled, 0);
        assert_eq!(on.diagnostics.images_rendered, 1);
    }

    #[test]
    fn hairline_mode_thins_strokes_but_leaves_fills_untouched() {
        // Pass 254.0 — the CAD "line weights off" display mode. A fat stroke
        // must collapse to ~1 device pixel; a FILL must be byte-for-byte
        // unchanged (only S/s/B/B* strokes change, never geometry).
        fn dark(pm: &tiny_skia::Pixmap) -> usize {
            pm.pixels()
                .iter()
                .filter(|p| p.red() < 128 && p.alpha() > 0)
                .count()
        }
        let hairline = RenderOptions {
            stroke_display: crate::font::StrokeDisplay::Hairline,
            ..Default::default()
        };

        // A 12-unit-wide horizontal stroke across the middle of a 100x100 page.
        let (doc, page) = doc_with_content("12 w 20 50 m 80 50 l S", "");
        let actual =
            render_page_with_view(&doc.view(), &page, 1.0, &RenderOptions::default()).unwrap();
        let hair = render_page_with_view(&doc.view(), &page, 1.0, &hairline).unwrap();
        let (a, h) = (dark(&actual.pixmap), dark(&hair.pixmap));
        assert!(a > 0, "the thick stroke paints in the default (a={a})");
        assert!(
            h * 3 < a,
            "hairline must collapse the 12 px stroke to ~1 px, a large drop (a={a} h={h})"
        );

        // A FILL alone renders IDENTICALLY in both modes — hairline never
        // touches fills, or a hatch built from thin fills would vanish.
        let (fdoc, fpage) = doc_with_content("0 0 0 rg 20 20 60 30 re f", "");
        let fa =
            render_page_with_view(&fdoc.view(), &fpage, 1.0, &RenderOptions::default()).unwrap();
        let fh = render_page_with_view(&fdoc.view(), &fpage, 1.0, &hairline).unwrap();
        assert_eq!(
            dark(&fa.pixmap),
            dark(&fh.pixmap),
            "hairline must not change a filled region"
        );
    }

    #[test]
    fn subpixel_culling_is_off_by_default_and_counted_when_on() {
        // The OPT-IN, lossy cull. Three things are asserted and the third
        // is the one that matters: that the default renders it, that the
        // flag drops it AND says so, and that the two rasters DIFFER.
        //
        // Without the last assertion this test would pass against an
        // implementation that counted the form and painted it anyway --
        // which is the failure mode a "did the counter go up?" test
        // cannot see, and the opposite of the one where a silent
        // optimisation drops content without counting it.
        let (doc, page) = doc_with_xobject(
            // 0.4 x 0.4 device px at scale 1.0: under the half-pixel bar
            // in both axes, and dark enough that its coverage shows.
            "q 0.4 0 0 0.4 20 20 cm /X1 Do Q",
            &form_dict("/BBox [0 0 1 1] /Resources << >>"),
            b"0 0 0 rg 0 0 1 1 re f",
        );

        let on = RenderOptions {
            subpixel_culling: true,
            ..Default::default()
        };

        let off =
            render_page_with_view(&doc.view(), &page, 1.0, &RenderOptions::default()).unwrap();
        let fast = render_page_with_view(&doc.view(), &page, 1.0, &on).unwrap();

        assert_eq!(
            off.diagnostics.subpixel_culled, 0,
            "the default must not drop anything -- decision 082 puts a lossy trade with the operator, so it cannot be the default"
        );
        assert_eq!(off.diagnostics.forms_rendered, 1);

        assert_eq!(
            fast.diagnostics.subpixel_culled, 1,
            "with the option on, the form is dropped AND counted"
        );
        assert_eq!(
            fast.diagnostics.forms_rendered, 0,
            "a dropped form is not a rendered one"
        );
        assert_eq!(
            fast.diagnostics.forms_culled, 0,
            "and it is NOT reported as the exact /BBox cull -- that one changes no pixel and this one does, so merging the counters would let a fidelity trade hide inside a correctness optimisation"
        );

        assert_ne!(
            off.pixmap.data(),
            fast.pixmap.data(),
            "the rasters must DIFFER. If they do not, either the form was painted anyway or the fixture is too small to contribute coverage -- and in both cases this test is asserting nothing about lossiness"
        );
    }

    #[test]
    fn form_partly_on_canvas_is_not_culled() {
        // The complement of the test above, and the one that would fail
        // if the cull were made greedier than §8.10.1 allows. The BBox
        // straddles the left edge, so part of it is on the canvas and the
        // form must run.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            &form_dict("/BBox [0 0 40 40] /Matrix [1 0 0 1 -20 -20] /Resources << >>"),
            b"0 0 0 rg 0 0 100 100 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.forms_culled, 0);
        assert_eq!(out.diagnostics.forms_rendered, 1);
        assert_eq!(
            pixel(&out.pixmap, 5, 95),
            (0, 0, 0),
            "the on-canvas part of the form still paints"
        );
    }

    #[test]
    fn form_bbox_clips_the_form_content() {
        // §8.10.1 step (c): "clip according to the form dictionary's
        // BBox entry." The form tries to fill the whole page.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            &form_dict("/BBox [0 0 10 10] /Resources << >>"),
            b"0 0 0 rg 0 0 100 100 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 5, 95), (0, 0, 0), "inside the BBox");
        assert_eq!(
            pixel(&out.pixmap, 50, 50),
            (255, 255, 255),
            "outside the BBox must stay paper white"
        );
    }

    #[test]
    fn form_bbox_is_clipped_after_matrix_not_before() {
        // The ORDER of §8.10.1's steps (b) then (c) is load-bearing: a
        // 2× Matrix makes the same BBox cover four times the page area.
        // A reader that clipped first would give a 10×10 result.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            &form_dict("/BBox [0 0 10 10] /Matrix [2 0 0 2 0 0] /Resources << >>"),
            b"0 0 0 rg 0 0 100 100 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        // User (15, 15) is inside the 20×20 transformed BBox…
        assert_eq!(pixel(&out.pixmap, 15, 85), (0, 0, 0));
        // …user (25, 25) is outside it.
        assert_eq!(pixel(&out.pixmap, 25, 75), (255, 255, 255));
    }

    #[test]
    fn form_bbox_corners_may_be_given_in_either_order() {
        // §7.9.5: a rectangle's two corners may be written in either
        // order, so `[10 10 0 0]` is the same box as `[0 0 10 10]`.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            &form_dict("/BBox [10 10 0 0] /Resources << >>"),
            b"0 0 0 rg 0 0 100 100 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 5, 95), (0, 0, 0));
        assert_eq!(pixel(&out.pixmap, 50, 50), (255, 255, 255));
    }

    #[test]
    fn a_zero_area_bbox_paints_nothing_and_is_not_an_error() {
        // §8.10 gotcha: "a BBox with zero width or height clips
        // everything away — legal, and means paint nothing." The
        // failure mode this guards against is treating the degenerate
        // rectangle as "no BBox" and painting the form UNCLIPPED, which
        // is the exact opposite of what the spec asks for.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            &form_dict("/BBox [10 10 10 90] /Resources << >>"),
            b"0 0 0 rg 0 0 100 100 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(ink_bbox(&out.pixmap), None, "a zero-width BBox painted");
        assert_eq!(out.diagnostics.forms_rendered, 1, "still a valid form");
    }

    #[test]
    fn form_graphics_state_is_inherited_but_not_leaked_back() {
        // §8.10.1: "the initial graphics state for the form shall be
        // inherited from the graphics state in effect at the time Do is
        // invoked", and step (e) restores afterwards — even though this
        // form leaves an UNBALANCED `q` behind (§8.4.2's balance rule is
        // per content stream; producers break it).
        let (doc, page) = doc_with_xobject(
            "1 0 0 rg /X1 Do 0 60 20 20 re f",
            &form_dict("/BBox [0 0 100 100] /Resources << >>"),
            b"0 0 20 20 re f q 0 0 1 rg",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        // The form inherited the caller's red fill (it never set one).
        assert_eq!(pixel(&out.pixmap, 10, 90), (255, 0, 0));
        // After the form, the caller's own red is intact — the form's
        // blue and its dangling `q` did not escape.
        assert_eq!(pixel(&out.pixmap, 10, 30), (255, 0, 0));
    }

    #[test]
    fn a_form_that_invokes_itself_is_stopped_by_the_cycle_guard() {
        // The primary unbounded-recursion risk in the renderer
        // (`iso32000__s__8.8.md`). The guard is keyed on the XObject's
        // OBJECT NUMBER, so it holds however the form reaches itself.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            &form_dict("/BBox [0 0 100 100] /Resources << /XObject << /X1 5 0 R >> >>"),
            b"0 0 0 rg 0 0 10 10 re f /X1 Do",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(
            pixel(&out.pixmap, 5, 95),
            (0, 0, 0),
            "the first pass must still paint"
        );
        assert_eq!(out.diagnostics.xobject_depth_overflows, 1);
        assert_eq!(out.diagnostics.forms_rendered, 1);
    }

    /// Build a chain of `depth` DISTINCT form XObjects, each invoking
    /// the next under the name `/X1`, with only the innermost one
    /// painting. Distinct objects mean the cycle guard never fires, so
    /// the only thing that can stop the chain is the stack-room guard.
    fn nested_form_chain(depth: usize) -> (Document, Page) {
        let mut extra: Vec<(u32, Vec<u8>)> = Vec::new();
        for i in 0..depth {
            let num = 5 + i as u32;
            let last = i + 1 == depth;
            let dict = if last {
                form_dict("/BBox [0 0 100 100] /Resources << >>")
            } else {
                form_dict(&format!(
                    "/BBox [0 0 100 100] /Resources << /XObject << /X1 {} 0 R >> >>",
                    num + 1
                ))
            };
            let body: &[u8] = if last {
                b"0 0 0 rg 0 0 10 10 re f"
            } else {
                b"/X1 Do"
            };
            extra.push((num, stream_object(&dict, body)));
        }
        doc_with_extra_objects(
            "/X1 Do",
            "/Resources << /XObject << /X1 5 0 R >> >>",
            &extra,
        )
    }

    #[test]
    fn a_32_deep_form_chain_renders_because_the_corpus_contains_one() {
        // veraPDF's PDF/A-1b §6.1.12 implementation-limits suite ships
        // `6-1-12-t08-pass-*.pdf`: a CONFORMANT file with a deliberate
        // chain of 32 nested form XObjects. §6.1.12 requires a reader
        // not to impose Annex C's implementation limits — and Annex C
        // has no form-nesting limit to impose in the first place, so
        // pdfcer's guard is pure policy and has to clear the corpus.
        //
        // This is the same shape of bug the 8 KiB MAX_TOKEN_LEN guard
        // had against `6-1-12-t02-pass-k.pdf` in the previous Pass: a
        // guard chosen from intuition about "real" documents rather
        // than from measurement.
        let (doc, page) = nested_form_chain(32);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(
            out.diagnostics.xobject_depth_overflows, 0,
            "a 32-deep chain is conformant and must render"
        );
        assert_eq!(out.diagnostics.forms_rendered, 32);
        assert!(
            ink_bbox(&out.pixmap).is_some(),
            "the innermost form must have painted"
        );
    }

    #[test]
    fn a_300_deep_form_chain_renders_on_a_declared_stack() {
        // Annex C sets no nesting limit, so a finite chain of distinct
        // forms renders as deep as the declared stack holds.
        let out = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| {
                crate::declare_thread_stack(64 << 20);
                let (doc, page) = nested_form_chain(300);
                render_page(&doc, &page, 1.0).unwrap()
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(out.diagnostics.xobject_depth_overflows, 0);
        assert_eq!(out.diagnostics.forms_rendered, 300);
        assert!(ink_bbox(&out.pixmap).is_some());
    }

    /// `depth` distinct objects of `kind`: forms whose `/BBox` shrinks a
    /// little each level, or full-cell tiling patterns, each painting the
    /// next and the innermost a blue square.
    fn shrinking_chain(depth: usize, patterns: bool) -> (Document, Page) {
        let paint = |next: u32| {
            if patterns {
                let res = format!("/Resources << /Pattern << /P {next} 0 R >> >>");
                (res, b"/Pattern cs /P scn 0 0 100 100 re f".to_vec())
            } else {
                let res = format!("/Resources << /XObject << /X1 {next} 0 R >> >>");
                (res, b"/X1 Do".to_vec())
            }
        };
        let mut extra: Vec<(u32, Vec<u8>)> = Vec::new();
        for i in 0..depth {
            let num = 5 + i as u32;
            let (res, body) = if i + 1 == depth {
                (
                    "/Resources << >>".to_string(),
                    b"0 0 1 rg 0 0 100 100 re f".to_vec(),
                )
            } else {
                paint(num + 1)
            };
            let dict = if patterns {
                format!(
                    "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
                     /BBox [0 0 100 100] /XStep 100 /YStep 100 {res}"
                )
            } else {
                let e = 0.25 * (i + 1) as f32;
                form_dict(&format!(
                    "/BBox [{e} {e} {} {}] {res}",
                    100.0 - e,
                    100.0 - e
                ))
            };
            extra.push((num, stream_object(&dict, &body)));
        }
        let (res, body) = paint(5);
        doc_with_extra_objects(std::str::from_utf8(&body).unwrap(), &res, &extra)
    }

    fn render_with_memory(doc: &Document, page: &Page, memory: Option<u64>) -> RenderedPage {
        let mut options = RenderOptions::default();
        if let Some(m) = memory {
            options.decode_limits = pdfcer_image_codec::peak::DecodeLimits::new(m);
        }
        render_page_with(doc, page, 1.0, &options).unwrap()
    }

    #[test]
    fn nested_box_clips_are_bounded_by_the_memory_budget() {
        // Each shrinking `/BBox` pins a 100 x 100 mask while its form runs.
        let (doc, page) = shrinking_chain(20, false);
        let out = render_with_memory(&doc, &page, None);
        assert_eq!(out.diagnostics.xobject_depth_overflows, 0);
        assert_eq!(pixel(&out.pixmap, 50, 50), (0, 0, 255));
        let out = render_with_memory(&doc, &page, Some(5 * 100 * 100));
        assert_eq!(out.diagnostics.xobject_depth_overflows, 1);
        assert!(out.diagnostics.forms_rendered < 20);
        assert_eq!(pixel(&out.pixmap, 50, 50), (255, 255, 255));
    }

    #[test]
    fn a_25_deep_tiling_chain_renders_and_is_bounded_by_memory() {
        // A finite chain of distinct patterns is not malformed; what each
        // level costs is the rasters it holds.
        let (doc, page) = shrinking_chain(25, true);
        let out = render_with_memory(&doc, &page, None);
        assert_eq!(out.diagnostics.color.patterns_unpainted, 0);
        assert_eq!(pixel(&out.pixmap, 50, 50), (0, 0, 255));
        let out = render_with_memory(&doc, &page, Some(1 << 20));
        assert!(out.diagnostics.color.patterns_unpainted > 0);
        assert_ne!(pixel(&out.pixmap, 50, 50), (0, 0, 255));
    }

    #[test]
    fn form_nesting_past_the_thread_stack_is_refused_not_overflowed() {
        // Distinct forms, so the cycle guard never fires: only the
        // stack-room guard can stop the chain, and the test terminating
        // on the default test thread is the assertion that matters.
        let (doc, page) = nested_form_chain(20_000);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.xobject_depth_overflows, 1);
        assert!(out.diagnostics.forms_rendered > 32);
        assert!(out.diagnostics.forms_rendered < 20_000);
        // The only form that paints sits past the guard.
        assert_eq!(ink_bbox(&out.pixmap), None);
    }

    #[test]
    fn form_without_resources_falls_back_to_the_callers_and_says_so() {
        // §7.8.3 case 3: obsolete (PDF ≤ 1.1) but not forbidden, so the
        // fallback happens — and, being non-conformant input, it is
        // disclosed rather than absorbed.
        let (doc, page) = doc_with_extra_objects(
            "/X1 Do",
            "/Resources << /XObject << /X1 5 0 R >> /Font << /F1 6 0 R >> >>",
            &[
                (
                    5,
                    stream_object(
                        &form_dict("/BBox [0 0 100 100]"),
                        b"BT /F1 40 Tf 5 40 Td (H) Tj ET",
                    ),
                ),
                (6, HELVETICA.as_bytes().to_vec()),
            ],
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_some(),
            "the caller's /F1 must have resolved"
        );
        assert!(
            out.diagnostics
                .sample_ops
                .iter()
                .any(|s| s.contains("without /Resources")),
            "the fallback must be disclosed: {:?}",
            out.diagnostics.sample_ops
        );
    }

    #[test]
    fn nested_form_without_resources_inherits_the_pages_not_the_callers() {
        // §7.8.3 bullet 4 names "the page on which they are used", so for
        // page -> A -> B with B resource-less, B's names resolve in the
        // PAGE's dictionary even though A has its own. `/X3` exists only in
        // the page's, so B paints only if the page's was used.
        let (doc, page) = doc_with_extra_objects(
            "/X1 Do",
            "/Resources << /XObject << /X1 5 0 R /X3 7 0 R >> >>",
            &[
                (
                    5,
                    stream_object(
                        &form_dict("/BBox [0 0 100 100] /Resources << /XObject << /X2 6 0 R >> >>"),
                        b"/X2 Do",
                    ),
                ),
                (
                    6,
                    stream_object(&form_dict("/BBox [0 0 100 100]"), b"/X3 Do"),
                ),
                (
                    7,
                    stream_object(
                        &form_dict("/BBox [0 0 100 100] /Resources << /ProcSet [/PDF] >>"),
                        b"0 0 50 50 re f",
                    ),
                ),
            ],
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.forms_rendered, 3);
        assert!(
            ink_bbox(&out.pixmap).is_some(),
            "B's /X3 must resolve in the page's resources"
        );
    }

    #[test]
    fn form_text_object_does_not_leak_across_the_boundary() {
        // §9.4.1 confines Tm/Tlm to one BT…ET. A form invoked INSIDE a
        // caller's text object (ill-formed per Figure 9, common in the
        // wild) must neither see nor move the caller's pen — but the
        // text STATE (font, size) is graphics state and IS inherited.
        let (doc, page) = doc_with_extra_objects(
            "BT /F1 30 Tf 5 60 Td /X1 Do (H) Tj ET",
            "/Resources << /XObject << /X1 5 0 R >> /Font << /F1 6 0 R >> >>",
            &[
                (
                    5,
                    stream_object(
                        &form_dict("/BBox [0 0 100 100] /Resources << >>"),
                        // A stray `Td` with no BT of its own: tolerated,
                        // and must not disturb the caller.
                        b"90 0 Td",
                    ),
                ),
                (6, HELVETICA.as_bytes().to_vec()),
            ],
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        let bbox = ink_bbox(&out.pixmap).expect("the glyph must still paint");
        assert!(
            bbox.0 < 20,
            "the form's Td moved the caller's pen: {bbox:?}"
        );
    }

    // ---------------------------------------------------------------
    // Image XObjects (§8.9) and inline images (§8.9.7)
    // ---------------------------------------------------------------

    /// An image XObject dictionary with the given extra entries.
    fn image_dict(extra: &str) -> String {
        format!("/Type /XObject /Subtype /Image /Width 2 /Height 2 {extra}")
    }

    /// Render a 2×2 image XObject over the whole page and return the
    /// four quadrant colours in sample order: (0,0), (1,0), (0,1), (1,1).
    fn quadrants(dict: &str, data: &[u8], prelude: &str) -> (RenderedPage, [(u8, u8, u8); 4]) {
        let (doc, page) =
            doc_with_xobject(&format!("q {prelude} {FULL_PAGE_CM} /X1 Do Q"), dict, data);
        let out = render_page(&doc, &page, 1.0).unwrap();
        let q = [
            pixel(&out.pixmap, 25, 25),
            pixel(&out.pixmap, 75, 25),
            pixel(&out.pixmap, 25, 75),
            pixel(&out.pixmap, 75, 75),
        ];
        (out, q)
    }

    #[test]
    fn gray_image_samples_land_where_the_unit_square_mapping_says() {
        // §8.9.3 orders samples by row from the image's UPPER-left;
        // §8.9.4 maps image space onto the user-space unit square whose
        // origin is its LOWER-left, via `[1/w 0 0 −1/h 0 1]`. So sample
        // (0,0) belongs at the TOP-left of the painted square. Getting
        // the −1/h wrong flips every image in the document.
        let (out, q) = quadrants(
            &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8"),
            &[0x00, 0xFF, 0xFF, 0x40],
            "",
        );
        assert_eq!(q[0], (0, 0, 0));
        assert_eq!(q[1], (255, 255, 255));
        assert_eq!(q[2], (255, 255, 255));
        assert_eq!(q[3], (0x40, 0x40, 0x40));
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.images_unsupported, 0);
        assert_eq!(out.diagnostics.deferred_ops, 0);
    }

    #[test]
    fn rgb_image_reads_three_components_per_sample() {
        let data = [
            0xFF, 0x00, 0x00, // (0,0) red
            0x00, 0xFF, 0x00, // (1,0) green
            0x00, 0x00, 0xFF, // (0,1) blue
            0xFF, 0xFF, 0x00, // (1,1) yellow
        ];
        let (_, q) = quadrants(
            &image_dict("/ColorSpace /DeviceRGB /BitsPerComponent 8"),
            &data,
            "",
        );
        assert_eq!(q, [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0)]);
    }

    #[test]
    fn cmyk_image_uses_the_same_conversion_as_the_k_operator() {
        // THE point of this test is the word "same". `DeviceCMYK` image
        // samples and the `k` operator are two entirely different code paths
        // — one goes through `image::Space::to_rgb` per sample, the other
        // through `interpret`'s operator dispatch — and both must land on the
        // single conversion in `pdfcer_color::color`. Two conversions that
        // disagree would paint an image and a filled rectangle of the same
        // CMYK in different colours inside one document, which is the exact
        // failure this crate's single-conversion-site rule exists to prevent.
        //
        // So the expectation is not a hard-coded triple: it is the OTHER
        // path's output, rendered from a content stream in the same layout.
        // A future change to the conversion moves both sides together and
        // this test keeps passing; a change that forks them fails it, which
        // is the only thing it can usefully detect.
        let data = [
            0xFF, 0x00, 0x00, 0x00, // solid cyan
            0x00, 0xFF, 0x00, 0x00, // solid magenta
            0x00, 0x00, 0xFF, 0x00, // solid yellow
            0x00, 0x00, 0x00, 0xFF, // solid black ink
        ];
        let (_, from_image) = quadrants(
            &image_dict("/ColorSpace /DeviceCMYK /BitsPerComponent 8"),
            &data,
            "",
        );

        // The same four inks as `k`-operator fills, one per quadrant of the
        // same 100×100 page (`FULL_PAGE_CM` is a 100-unit square).
        let (doc, page) = doc_with_content(
            "1 0 0 0 k 0 50 50 50 re f \
             0 1 0 0 k 50 50 50 50 re f \
             0 0 1 0 k 0 0 50 50 re f \
             0 0 0 1 k 50 0 50 50 re f",
            "",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        let from_operator = [
            pixel(&out.pixmap, 25, 25),
            pixel(&out.pixmap, 75, 25),
            pixel(&out.pixmap, 25, 75),
            pixel(&out.pixmap, 75, 75),
        ];
        // Equal to within ±1 per channel, and the ±1 is NOT colour slack.
        // The two paths reach the pixmap by different routes: an image sample
        // is written as a `ColorU8` directly, whereas a fill goes through
        // tiny-skia's premultiplied `PremultipliedColorU8`, whose
        // multiply-then-divide-by-alpha round trip loses up to one 8-bit step.
        // Measured here as `(237,2,140)` from the image vs `(237,1,140)` from
        // the fill for solid magenta. That is a rasterizer quantisation
        // artefact that predates this test and is invisible on screen; a real
        // conversion fork would show up as tens of steps, not one. Asserting
        // exact equality would therefore be asserting something about
        // tiny-skia's premultiply rounding, not about colour agreement.
        for (i, (img, op)) in from_image.iter().zip(&from_operator).enumerate() {
            let d = [
                (i32::from(img.0) - i32::from(op.0)).abs(),
                (i32::from(img.1) - i32::from(op.1)).abs(),
                (i32::from(img.2) - i32::from(op.2)).abs(),
            ];
            assert!(
                d.iter().all(|&v| v <= 1),
                "quadrant {i}: image {img:?} vs k-operator {op:?} differ by {d:?}"
            );
        }

        // And pin ONE landmark absolutely, so a fork that broke both paths
        // identically still fails: solid cyan ink is the reference's
        // (0, 174, 239), not the naive additive formula's (0, 255, 255).
        assert_eq!(from_image[0], (0, 174, 239), "solid cyan");
    }

    #[test]
    fn indexed_image_looks_each_sample_up_in_the_palette() {
        // §8.6.6.3 with a byte-STRING lookup (the form the spec's own
        // example uses). hival 1 → a two-entry palette: 0 red, 1 green.
        // At 1 bpc each ROW is padded to a whole byte (§8.9.3), so the
        // data is two bytes: row 0 = samples 0,1; row 1 = samples 1,0.
        let (_, q) = quadrants(
            &image_dict("/ColorSpace [/Indexed /DeviceRGB 1 <FF000000FF00>] /BitsPerComponent 1"),
            &[0b0100_0000, 0b1000_0000],
            "",
        );
        assert_eq!(q, [(255, 0, 0), (0, 255, 0), (0, 255, 0), (255, 0, 0)]);
    }

    #[test]
    fn indexed_default_decode_passes_samples_through_unchanged() {
        // Table 90's `Indexed` default is `[0 2ⁿ−1]`, NOT `[0 1]` — the
        // most-often-got-wrong row in the table. With 8 bpc and a
        // 4-entry palette, a `[0 1]` default would collapse every index
        // to 0 and paint the image a solid colour.
        let (_, q) = quadrants(
            &image_dict(
                "/ColorSpace [/Indexed /DeviceRGB 3 <FF0000 00FF00 0000FF FFFF00>] \
                 /BitsPerComponent 8",
            ),
            &[0, 1, 2, 3],
            "",
        );
        assert_eq!(q, [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0)]);
    }

    #[test]
    fn decode_array_one_zero_inverts_intensities() {
        // §8.9.5.2 NOTE 3: "if the colour space is DeviceGray and the
        // Decode array is [1.0 0.0], an input value of 0 is mapped to
        // 1.0 (white)". `Dmin > Dmax` IS the inversion mechanism — a
        // reader that min/max-normalizes the pair (correct for a
        // rectangle, §7.9.5) destroys it.
        let plain = quadrants(
            &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8"),
            &[0x00, 0xFF, 0xFF, 0x00],
            "",
        )
        .1;
        let inverted = quadrants(
            &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8 /Decode [1 0]"),
            &[0x00, 0xFF, 0xFF, 0x00],
            "",
        )
        .1;
        assert_eq!(
            plain,
            [(0, 0, 0), (255, 255, 255), (255, 255, 255), (0, 0, 0)]
        );
        assert_eq!(
            inverted,
            [(255, 255, 255), (0, 0, 0), (0, 0, 0), (255, 255, 255)]
        );
    }

    #[test]
    fn image_mask_paints_the_current_colour_and_leaves_the_rest_alone() {
        // §8.9.6.2: a stencil mask "designates places where the current
        // colour shall be painted"; masked-out areas "retain their
        // former contents." The DEFAULT Decode `[0 1]` means
        // **0 = ink** — the opposite of the usual bitmap intuition.
        let (out, q) = quadrants(
            // No /ColorSpace, no /BitsPerComponent — both are the
            // conformant form for an image mask.
            &image_dict("/ImageMask true"),
            &[0b0100_0000, 0b1000_0000],
            "1 0 0 rg",
        );
        assert_eq!(q[0], (255, 0, 0), "sample 0 marks with the fill colour");
        assert_eq!(q[1], (255, 255, 255), "sample 1 leaves the page alone");
        assert_eq!(q[2], (255, 255, 255));
        assert_eq!(q[3], (255, 0, 0));
        assert_eq!(out.diagnostics.images_rendered, 1);
    }

    #[test]
    fn image_mask_decode_one_zero_reverses_the_polarity() {
        // §8.9.6.2: "if the Decode array is [1 0], these meanings shall
        // be reversed" — the standard idiom, and by far the commonest
        // way producers emit stencil masks.
        let (_, q) = quadrants(
            &image_dict("/ImageMask true /Decode [1 0]"),
            &[0b0100_0000, 0b1000_0000],
            "0 0 1 rg",
        );
        assert_eq!(q[0], (255, 255, 255));
        assert_eq!(q[1], (0, 0, 255));
        assert_eq!(q[2], (0, 0, 255));
        assert_eq!(q[3], (255, 255, 255));
    }

    #[test]
    fn icc_based_image_falls_back_to_the_component_count() {
        // color__iccbased.md: pdfcer does not parse ICC profiles, so the
        // space is taken from the stream's /N (3 → RGB), which is what
        // /Alternate would have defaulted to anyway.
        let (doc, page) = doc_with_extra_objects(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            "/Resources << /XObject << /X1 5 0 R >> >>",
            &[
                (
                    5,
                    stream_object(
                        &image_dict("/ColorSpace [/ICCBased 6 0 R] /BitsPerComponent 8"),
                        &[
                            0xFF, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
                        ],
                    ),
                ),
                // A minimal ICC stream: pdfcer only ever reads its /N.
                (6, stream_object("/N 3", b"not-a-real-profile")),
            ],
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 25, 25), (255, 0, 0));
        assert_eq!(pixel(&out.pixmap, 75, 75), (255, 255, 255));
        assert_eq!(out.diagnostics.images_rendered, 1);
    }

    #[test]
    fn flate_encoded_image_decodes_through_the_filter_chain() {
        use flate2::Compression;
        use flate2::write::ZlibEncoder;
        use std::io::Write as _;

        let raw = [0x00u8, 0xFF, 0xFF, 0x00];
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw).unwrap();
        let compressed = enc.finish().unwrap();

        let (_, q) = quadrants(
            &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode"),
            &compressed,
            "",
        );
        assert_eq!(q, [(0, 0, 0), (255, 255, 255), (255, 255, 255), (0, 0, 0)]);
    }

    /// The synthetic JPEG codestreams from `pdfcer-core`'s DCT tests,
    /// pulled in by `include!` rather than copied.
    ///
    /// One provenance record, one generator
    /// (`tools/gen-jpeg-fixtures.py`), one set of bytes — a duplicated
    /// copy here would drift the moment either side regenerated, and
    /// `docs/LEGAL.md` §5 wants exactly one place where "where did this
    /// test data come from?" is answered. The included file is
    /// `#[cfg(test)]`-only inside `pdfcer-core`, so it is not reachable
    /// as a normal cross-crate path.
    ///
    /// Declared at FILE scope (see the note above `mod tests`) and
    /// aliased here so every `jpeg::` call site below is unchanged. The
    /// declaration cannot live in this module: a `#[path]` inside an inline
    /// `mod tests` resolves through a phantom `src/tests/` directory, which
    /// Linux cannot traverse.
    use crate::jpeg_fixtures as jpeg;

    #[test]
    fn image_with_corrupt_codec_data_is_counted_not_fatal() {
        // "Fuzzy, never sneaky": nothing is drawn, the shortfall is
        // named, and the REST of the page still renders.
        //
        // The bytes are a bare JP2 signature box with no codestream
        // behind it. Before Pass 2.3 this test asserted the *codec* was
        // unimplemented; now that all four are built, the same input
        // exercises the fail-clean path instead — corrupt in, refused
        // out, never plausible-looking garbage (decision 001 §6.1.4).
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q 0 0 0 rg 0 0 10 10 re f"),
            &image_dict("/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /JPXDecode"),
            b"\x00\x00\x00\x0CjP  ",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_unsupported, 1);
        assert_eq!(
            out.diagnostics.images_codec_unsupported, 0,
            "the codec IS built; this is broken data, not a missing decoder"
        );
        assert_eq!(out.diagnostics.images_rendered, 0);
        assert!(
            out.diagnostics
                .image_notes
                .iter()
                .any(|n| n.contains("JPXDecode")),
            "the failing codec must still be named: {:?}",
            out.diagnostics.image_notes
        );
        // The image drew nothing…
        assert_eq!(pixel(&out.pixmap, 50, 50), (255, 255, 255));
        // …and the rest of the page is unaffected.
        assert_eq!(pixel(&out.pixmap, 5, 95), (0, 0, 0));
    }

    #[test]
    fn dct_rgb_jpeg_renders_through_the_codec_path() {
        // Pass 2.1's headline: a real JPEG, decoded and painted, with
        // §8.9.4's sample ordering intact. Source pixels are red,
        // green, blue, white at quality 90, so the assertions are
        // "recognizably that colour" rather than exact bytes.
        let (out, q) = quadrants(
            &image_dict("/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode"),
            jpeg::RGB_2X2,
            "",
        );
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.images_unsupported, 0);
        assert_eq!(out.diagnostics.images_codec_unsupported, 0);
        assert!(q[0].0 > 200 && q[0].1 < 60, "top-left red: {:?}", q[0]);
        assert!(q[1].1 > 200 && q[1].0 < 60, "top-right green: {:?}", q[1]);
        assert!(q[2].2 > 200 && q[2].0 < 60, "bottom-left blue: {:?}", q[2]);
        assert!(
            q[3].0 > 200 && q[3].2 > 200,
            "bottom-right white: {:?}",
            q[3]
        );
    }

    // ---------------------------------------------------------------
    // Bilevel codecs (§7.4.6 CCITT, §7.4.7 JBIG2) — Pass 2.2
    // ---------------------------------------------------------------

    /// The synthetic CCITT/JBIG2 codestreams from `pdfcer-core`'s bilevel
    /// tests, pulled in the same way and for the same reason as
    /// [`jpeg`]: one provenance record, one generator
    /// (`tools/gen-bilevel-fixtures.py`), one set of bytes.
    use crate::bilevel_fixtures as bilevel;

    /// A 16 × 4 bilevel image XObject dictionary with the given extras.
    ///
    /// The fixture is 16 × 4 rather than 2 × 2 because a fax codec's
    /// bugs are *stride* bugs: a 2-pixel row cannot tell a correct
    /// `ceil(columns / 8)` stride from an incorrect one, and a 4-row
    /// image is the smallest that exercises a 2-D coder's reference
    /// line.
    fn bilevel_dict(extra: &str) -> String {
        format!("/Type /XObject /Subtype /Image /Width 16 /Height 4 {extra}")
    }

    /// The four corners of the 16 × 4 fixture as rendered over the whole
    /// page: (left, right) of image row 0, then (left, right) of row 1.
    ///
    /// Row 0's samples are `00 FF` — left half black, right half white
    /// under DeviceGray's default `Decode [0 1]`, because `/BlackIs1`
    /// defaults to false and 0 is black. Row 1 is the mirror image, so
    /// the four probes together catch both an inverted polarity and a
    /// shifted row stride.
    fn bilevel_probes(out: &RenderedPage) -> [(u8, u8, u8); 4] {
        [
            pixel(&out.pixmap, 10, 10),
            pixel(&out.pixmap, 90, 10),
            pixel(&out.pixmap, 10, 35),
            pixel(&out.pixmap, 90, 35),
        ]
    }

    const BLACK: (u8, u8, u8) = (0, 0, 0);
    const WHITE: (u8, u8, u8) = (255, 255, 255);

    #[test]
    fn ccitt_group4_image_renders_through_the_codec_path() {
        // Pass 2.2's headline for CCITT: a real T.6 bit stream decoded,
        // unpacked at one bit per sample, and painted the right way up
        // and the right way round.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &bilevel_dict(
                "/ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /CCITTFaxDecode \
                 /DecodeParms << /K -1 /Columns 16 /Rows 4 >>",
            ),
            bilevel::CCITT_G4_16X4,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.images_unsupported, 0);
        assert_eq!(out.diagnostics.images_codec_unsupported, 0);
        assert_eq!(
            bilevel_probes(&out),
            [BLACK, WHITE, WHITE, BLACK],
            "row 0 is black|white, row 1 is white|black"
        );
    }

    #[test]
    fn ccitt_black_is_1_inverts_the_rendered_page() {
        // The polarity trap, asserted where an operator would see it.
        // Same bytes, `/BlackIs1 true`, every probe flips.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &bilevel_dict(
                "/ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /CCITTFaxDecode \
                 /DecodeParms << /K -1 /Columns 16 /Rows 4 /BlackIs1 true >>",
            ),
            bilevel::CCITT_G4_16X4,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(bilevel_probes(&out), [WHITE, BLACK, BLACK, WHITE]);
    }

    #[test]
    fn ccitt_group3_variants_render_identically() {
        // K = 0 and K > 0 are structurally different bit streams; the
        // picture is the same, so the page must be too.
        for (label, k, data) in [
            ("K = 0", "0", bilevel::CCITT_G3_1D_16X4),
            ("K > 0", "4", bilevel::CCITT_G3_2D_16X4),
        ] {
            let (doc, page) = doc_with_xobject(
                &format!("q {FULL_PAGE_CM} /X1 Do Q"),
                &bilevel_dict(&format!(
                    "/ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /CCITTFaxDecode \
                     /DecodeParms << /K {k} /Columns 16 /Rows 4 >>"
                )),
                data,
            );
            let out = render_page(&doc, &page, 1.0).unwrap();
            assert_eq!(out.diagnostics.images_rendered, 1, "{label}");
            assert_eq!(
                bilevel_probes(&out),
                [BLACK, WHITE, WHITE, BLACK],
                "{label}"
            );
        }
    }

    #[test]
    fn ccitt_stencil_mask_paints_the_fill_colour_where_the_sample_is_zero() {
        // §8.9.6.2: an image mask carries no colour — its 1-bit samples
        // say only "mark the page with the current non-stroking colour".
        // `/Decode` defaults to `[0 1]`, so **0 marks**, which composes
        // with `/BlackIs1` false to put ink exactly where the fax said
        // black. This is the shape most real CCITT images take.
        let (doc, page) = doc_with_xobject(
            &format!("q 1 0 0 rg {FULL_PAGE_CM} /X1 Do Q"),
            &bilevel_dict(
                "/ImageMask true /Filter /CCITTFaxDecode \
                 /DecodeParms << /K -1 /Columns 16 /Rows 4 >>",
            ),
            bilevel::CCITT_G4_16X4,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(
            bilevel_probes(&out),
            [(255, 0, 0), WHITE, WHITE, (255, 0, 0)],
            "ink where the sample is 0, untouched page elsewhere"
        );
    }

    #[test]
    fn jbig2_image_renders_identically_to_the_ccitt_one() {
        // The two bilevel codecs reach PDF's "0 is black" convention by
        // completely different routes — CCITT through `/BlackIs1`'s
        // default, JBIG2 through the unconditional inverse of T.88's
        // "1 is black" — so rendering the same picture through both is
        // the strongest available check that neither is flipped.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &bilevel_dict("/ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /JBIG2Decode"),
            bilevel::JBIG2_MMR_16X4,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.images_codec_unsupported, 0);
        assert_eq!(bilevel_probes(&out), [BLACK, WHITE, WHITE, BLACK]);
    }

    #[test]
    fn jbig2_is_still_refused_inside_an_inline_image() {
        // §7.4.7 / §8.9.7: "the JBIG2Decode filter shall not be used
        // with inline images." Implementing the codec must not relax
        // the construct-level rule.
        let (doc, page) = doc_with_content(
            "q 100 0 0 100 0 0 cm BI /W 16 /H 4 /BPC 1 /CS /G /F /JBIG2Decode ID \
             \x00\x00 EI Q",
            "",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 0);
        assert_eq!(out.diagnostics.images_codec_unsupported, 1);
    }

    // ---------------------------------------------------------------
    // JPXDecode (§7.4.9, §8.9.5 Table 89) — Pass 2.3
    // ---------------------------------------------------------------

    /// The synthetic JPEG 2000 codestreams from `pdfcer-core`'s JPX
    /// tests, pulled in the same way and for the same reason as
    /// [`jpeg`] and [`bilevel`]: one provenance record, one generator
    /// (`tools/gen-jpx-fixtures.py`), one set of bytes.
    use crate::jpx_fixtures as jpx;

    /// A 4 × 2 JPX image XObject dictionary with the given extras.
    ///
    /// `/ColorSpace` and `/BitsPerComponent` are deliberately NOT in the
    /// base string: Table 89 makes both optional for this filter, so
    /// the bare dictionary is the conformant baseline and anything more
    /// is something a specific test chose to say.
    fn jpx_dict(extra: &str) -> String {
        format!("/Type /XObject /Subtype /Image /Width 4 /Height 2 /Filter /JPXDecode {extra}")
    }

    /// The eight pixels of a 4 × 2 image rendered over the whole page,
    /// in sample order (row 0 left to right, then row 1).
    fn jpx_probes(out: &RenderedPage) -> [(u8, u8, u8); 8] {
        let mut probes = [(0, 0, 0); 8];
        for (i, slot) in probes.iter_mut().enumerate() {
            let x = 12 + 25 * (i % 4);
            let y = if i < 4 { 25 } else { 75 };
            *slot = pixel(&out.pixmap, x as u32, y);
        }
        probes
    }

    #[test]
    fn jpx_renders_with_no_colour_space_in_the_dictionary() {
        // THE Pass 2.3 headline, and the half of Table 89's inversion a
        // conventional reader gets wrong: "/ColorSpace is Required for
        // images, EXCEPT those that use the JPXDecode filter". This
        // dictionary carries neither /ColorSpace nor /BitsPerComponent
        // and is fully conformant; a reader that hard-requires either
        // draws nothing.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &jpx_dict(""),
            jpx::JPX_RGB_8_JP2,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.images_unsupported, 0);
        assert_eq!(out.diagnostics.images_codec_unsupported, 0);
        let q = jpx_probes(&out);
        assert!(q[0].0 > 200 && q[0].1 < 60, "sample 0 red: {:?}", q[0]);
        assert!(q[1].1 > 200 && q[1].0 < 60, "sample 1 green: {:?}", q[1]);
        assert!(q[2].2 > 200 && q[2].0 < 60, "sample 2 blue: {:?}", q[2]);
        assert_eq!(q[3], (255, 255, 255), "sample 3 white");
        assert_eq!(q[7], (0, 0, 0), "sample 7 black");
    }

    #[test]
    fn jpx_grayscale_codestream_supplies_devicegray() {
        // §7.4.9's terminal fallback rung: one channel means
        // DeviceGray. The fixture is a RAW codestream (no JP2 boxes, so
        // no colour specification at all), which is the case that can
        // ONLY be resolved by channel count.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            "/Type /XObject /Subtype /Image /Width 16 /Height 4 /Filter /JPXDecode",
            jpx::JPX_GRAY_8_J2K,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        // Fixture row 0 is eight black samples then eight white; row 1
        // is the mirror. Probed the same way as the bilevel fixtures.
        assert_eq!(bilevel_probes(&out), [BLACK, WHITE, WHITE, BLACK]);
    }

    #[test]
    fn jpx_present_colour_space_still_wins() {
        // The OTHER direction of the same rule, and the one a
        // "codestream always wins for JPX" reading breaks: Table 89
        // says "If ColorSpace is present, any colour space
        // specifications in the JPEG2000 data shall be ignored."
        //
        // A DeviceGray dictionary over an RGB codestream therefore
        // paints ONE component per pixel. The disagreement is counted;
        // the dictionary is obeyed.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &jpx_dict("/ColorSpace /DeviceGray"),
            jpx::JPX_RGB_8_JP2,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.codec_geometry_mismatch, 1);
        let q = jpx_probes(&out);
        // Sample 0's first component is 255 (the red channel), read as
        // grey — so white, not red. If the codestream had overridden
        // the dictionary this would be red instead.
        assert_eq!(q[0], (255, 255, 255), "R=255 read as grey: {:?}", q[0]);
    }

    #[test]
    fn jpx_ignores_bits_per_component_and_decode() {
        // Table 89, both halves: `/BitsPerComponent` "shall be ignored
        // if present", and `Decode` "shall be ignored" when
        // `ImageMask` is false. The dictionary below states a wrong
        // depth AND an inverting `/Decode`; obeying either produces a
        // visibly different picture, so a single render settles both.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &jpx_dict("/ColorSpace /DeviceRGB /BitsPerComponent 16 /Decode [1 0 1 0 1 0]"),
            jpx::JPX_RGB_8_JP2,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(
            out.diagnostics.codec_geometry_mismatch, 1,
            "a stated /BitsPerComponent is counted even though it is ignored"
        );
        let q = jpx_probes(&out);
        assert!(
            q[0].0 > 200 && q[0].1 < 60,
            "sample 0 must still be red, not cyan: {:?}",
            q[0]
        );
        assert_eq!(q[3], (255, 255, 255), "white must not invert to black");
    }

    #[test]
    fn jpx_in_codestream_alpha_is_ignored_by_default_and_composited_when_switched_on() {
        // `/SMaskInData`'s default of 0 means "encoded soft-mask image
        // information shall be ignored", so an RGBA codestream with no
        // `/SMaskInData` is an ordinary OPAQUE image — a decoder that
        // always composites the alpha it found is wrong in exactly the
        // way that looks right. With `/SMaskInData 1` the same bytes
        // carry a soft mask, and since Pass 1.1 item 6.3 pdfcer
        // composites it.
        //
        // The fixture's alpha runs 255, 170, 85, 0, 0, 85, 170, 255
        // against colours red, green, blue, white, cyan, magenta,
        // yellow, black. Sample 4 (cyan at alpha 0) is the
        // discriminating probe: opaque it is cyan, composited it is the
        // white page.
        for (entry, expect_alpha) in [("", false), ("/SMaskInData 1", true)] {
            let (doc, page) = doc_with_xobject(
                &format!("q {FULL_PAGE_CM} /X1 Do Q"),
                &jpx_dict(entry),
                jpx::JPX_RGBA_8_JP2,
            );
            let out = render_page(&doc, &page, 1.0).unwrap();
            assert_eq!(out.diagnostics.images_rendered, 1, "{entry:?}");
            assert_eq!(
                out.diagnostics.mask_applied.get("jpx-embedded-alpha"),
                expect_alpha.then_some(&1),
                "{entry:?}: {:?}",
                out.diagnostics.mask_applied
            );
            assert_eq!(
                out.diagnostics.images_mask_unsupported, 0,
                "{entry:?}: nothing here is a refusal"
            );
            // Either way the colours are the colour channels, not the
            // colour channels shifted along by an interleaved alpha.
            let q = jpx_probes(&out);
            assert!(
                q[0].0 > 200 && q[0].1 < 60,
                "{entry:?} sample 0 (alpha 255 either way) must be red: {:?}",
                q[0]
            );
            // Sample 4: cyan at alpha 0.
            let (r, g, b) = q[4];
            if expect_alpha {
                assert!(
                    r > 250 && g > 250 && b > 250,
                    "/SMaskInData 1 must make sample 4 vanish into the white page: {:?}",
                    q[4]
                );
            } else {
                assert!(
                    r < 60 && g > 200 && b > 200,
                    "with no /SMaskInData sample 4 must stay cyan: {:?}",
                    q[4]
                );
            }
            // Sample 2: blue at alpha 85 — an INTERMEDIATE value, so it
            // is the one that separates "alpha applied" from "alpha
            // applied and premultiplied correctly". Over white,
            // 85/255 of blue leaves r = g = 170.
            if expect_alpha {
                let (r, g, b) = q[2];
                assert!(
                    r.abs_diff(170) <= 3 && g.abs_diff(170) <= 3 && b > 250,
                    "sample 2 must be blue at one third opacity over white: {:?}",
                    q[2]
                );
            }
        }
    }

    #[test]
    fn jpx_smask_in_data_two_draws_the_preblended_image_and_names_it() {
        // Recognize-and-defer: the picture is drawn from the preblended
        // channels (a real image, not a grey box) and the shortfall is
        // counted by name rather than silently approximated.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &jpx_dict("/SMaskInData 2"),
            jpx::JPX_RGBA_8_JP2,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.jpx_smask_in_data_preblended, 1);
        assert!(
            out.diagnostics
                .image_notes
                .iter()
                .any(|n| n.contains("SMaskInData 2")),
            "the deferral must be named: {:?}",
            out.diagnostics.image_notes
        );
        let q = jpx_probes(&out);
        assert!(q[0].0 > 200 && q[0].1 < 60, "sample 0 red: {:?}", q[0]);
    }

    #[test]
    fn jpx_cmyk_renders_through_the_four_component_path() {
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &jpx_dict(""),
            jpx::JPX_CMYK_8_JP2,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        let q = jpx_probes(&out);
        // Sample 0 is pure cyan ink; sample 3 is pure black ink; sample
        // 7 is no ink at all. The bounds are the CALIBRATED conversion's
        // (`pdfcer_color::color`): solid cyan is (0, 174, 239) — cyan-ish but
        // well short of the naive formula's (0, 255, 255) — and solid black
        // ink alone is the reference's warm near-black (35, 31, 32), NOT
        // #000000. Only "no ink" is still exactly paper white, which is
        // pinned in the table precisely because it is observable.
        assert!(
            q[0].0 < 40 && q[0].1 > 150 && q[0].2 > 200,
            "sample 0 cyan: {:?}",
            q[0]
        );
        assert!(
            q[3].0 < 50 && q[3].1 < 50 && q[3].2 < 50,
            "sample 3 K=255 (near-black, not pure black): {:?}",
            q[3]
        );
        assert_eq!(q[7], (255, 255, 255), "sample 7 no ink");
    }

    #[test]
    fn jpx_image_mask_honours_decode_and_thresholds_the_delivered_depth() {
        // The one case where a JPX image's `/Decode` IS honoured:
        // §7.4.9 says it "shall be ignored, except in the case where
        // the image is treated as a mask; that is, when `ImageMask` is
        // true". Both polarities are checked, so a stencil path that
        // ignored `/Decode` for JPX along with everything else would
        // fail on the second half.
        //
        // It also pins the threshold: §7.4.9 requires a mask
        // codestream to carry 1-bit samples, but pdfcer normalizes every
        // JPX depth to 8 bits, so those samples arrive as 0 and 255.
        // Reading them one bit at a time would unpack eight pixels out
        // of every one. The 16 × 4 grayscale fixture's first two rows
        // are exactly 0 and 255, which is what a conformant 1-bit mask
        // looks like after normalization.
        //
        // `/BitsPerComponent 8` is stated deliberately: §8.9.6.2 wants
        // 1 for an image mask, Table 89 says ignore it for this filter,
        // and the more specific rule wins — a reader that refuses here
        // rejects a conformant file.
        for (decode, expect) in [
            ("", [BLACK, WHITE, WHITE, BLACK]),
            ("/Decode [1 0]", [WHITE, BLACK, BLACK, WHITE]),
        ] {
            let (doc, page) = doc_with_xobject(
                &format!("q 0 0 0 rg {FULL_PAGE_CM} /X1 Do Q"),
                &format!(
                    "/Type /XObject /Subtype /Image /Width 16 /Height 4 /ImageMask true \
                     /BitsPerComponent 8 /Filter /JPXDecode {decode}"
                ),
                jpx::JPX_GRAY_8_JP2,
            );
            let out = render_page(&doc, &page, 1.0).unwrap();
            assert_eq!(out.diagnostics.images_rendered, 1, "{decode:?}");
            assert_eq!(bilevel_probes(&out), expect, "{decode:?}");
        }
    }

    #[test]
    fn jpx_is_still_refused_inside_an_inline_image() {
        // §7.4.9: "This filter shall only be applied to image XObjects,
        // and not to inline images." §8.9.7 says the same from the
        // other side. Implementing the codec must not relax the
        // construct-level rule — the same guarantee the JBIG2 test
        // above makes.
        let (doc, page) = doc_with_content(
            "q 100 0 0 100 0 0 cm BI /W 4 /H 2 /F /JPXDecode ID \x00\x00 EI Q",
            "",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 0);
        assert_eq!(out.diagnostics.images_codec_unsupported, 1);
    }

    #[test]
    fn dct_progressive_jpeg_renders() {
        // 14% of the measured corpus (decision 005 §3.2). A
        // baseline-only decoder leaves one JPEG in seven undrawn.
        let (out, q) = quadrants(
            &image_dict("/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode"),
            jpeg::RGB_2X2_PROGRESSIVE,
            "",
        );
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert!(q[0].0 > 200 && q[0].1 < 60, "top-left red: {:?}", q[0]);
    }

    #[test]
    fn dct_grayscale_jpeg_renders_one_component_per_sample() {
        let (out, q) = quadrants(
            &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode"),
            jpeg::GRAY_2X2,
            "",
        );
        assert_eq!(out.diagnostics.images_rendered, 1);
        // Source ramp 0, 85, 170, 255, monotonically increasing.
        assert!(q[0].0 < 25, "{:?}", q[0]);
        assert!(q[3].0 > 230, "{:?}", q[3]);
        assert!(q[0].0 < q[1].0 && q[1].0 < q[2].0);
    }

    #[test]
    fn dct_jpeg_behind_an_ascii85_prefix_renders() {
        // `/Filter [/ASCII85Decode /DCTDecode]` — the byte-stream
        // prefix runs first, then the terminal codec (decision 005
        // §4.6).
        let mut armoured = String::new();
        for chunk in jpeg::RGB_2X2.chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            let mut value = u32::from_be_bytes(word);
            let mut group = [0u8; 5];
            for slot in group.iter_mut().rev() {
                *slot = b'!' + (value % 85) as u8;
                value /= 85;
            }
            armoured.extend(group[..chunk.len() + 1].iter().map(|&b| b as char));
        }
        armoured.push_str("~>");
        let (out, q) = quadrants(
            &image_dict(
                "/ColorSpace /DeviceRGB /BitsPerComponent 8 \
                 /Filter [/ASCII85Decode /DCTDecode]",
            ),
            armoured.as_bytes(),
            "",
        );
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert!(q[0].0 > 200 && q[0].1 < 60, "top-left red: {:?}", q[0]);
    }

    #[test]
    fn dct_cmyk_jpeg_is_drawn_and_counted() {
        // CMYK_2X2 is APP14 transform 0 with no /Decode — decision 006
        // §4.4's R30 shape. Raw samples pass through (R29: no engine
        // inverts), `/Decode` owns polarity, and because nothing here
        // declares the polarity the R30 counter — not the benign YCCK
        // census — must fire, with its named note.
        let (out, _) = quadrants(
            &image_dict("/ColorSpace /DeviceCMYK /BitsPerComponent 8 /Filter /DCTDecode"),
            jpeg::CMYK_2X2,
            "",
        );
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.dct_cmyk_polarity_unverifiable, 1);
        assert_eq!(
            out.diagnostics.dct_cmyk_images, 0,
            "the benign census is YCCK (transform 1/2) only"
        );
        assert!(
            out.diagnostics
                .image_notes
                .iter()
                .any(|n| n.contains("polarity unverifiable")),
            "{:?}",
            out.diagnostics.image_notes
        );
    }

    #[test]
    fn dct_geometry_disagreement_is_counted_and_the_image_still_draws() {
        // The dictionary says 4x4, the codestream says 2x2. The pixmap
        // follows the dictionary (§8.9.4 placement); the row stride
        // follows the codestream. Neither shears nor moves the picture,
        // and the divergence is reported.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            "/Type /XObject /Subtype /Image /Width 4 /Height 4 \
             /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode",
            jpeg::RGB_2X2,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.codec_geometry_mismatch, 1);
    }

    #[test]
    fn arithmetic_coded_jpeg_is_refused_by_feature_name() {
        // Rule R27: an operator must be able to tell WHICH feature is
        // missing without reading the code. SOF9 = extended sequential,
        // arithmetic coding.
        let sof9: &[u8] = &[
            0xFF, 0xD8, // SOI
            0xFF, 0xC9, 0x00, 0x0B, // SOF9, length 11
            0x08, 0x00, 0x02, 0x00, 0x02, 0x01, // 8-bit, 2x2, 1 component
            0x01, 0x11, 0x00, // component spec
            0xFF, 0xDA, // SOS
        ];
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode"),
            sof9,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_unsupported, 1);
        assert_eq!(
            out.diagnostics
                .codec_feature_unsupported
                .get("DCT/arithmetic"),
            Some(&1),
            "counted BY NAME: {:?}",
            out.diagnostics.codec_feature_unsupported
        );
        // A named sub-feature is NOT "the codec is missing".
        assert_eq!(out.diagnostics.images_codec_unsupported, 0);
    }

    #[test]
    fn corrupt_jpeg_data_is_refused_without_drawing_anything() {
        // Fail-clean at the codec layer: SOI + EOI with no frame.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            &image_dict("/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode"),
            b"\xFF\xD8\xFF\xD9",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_unsupported, 1);
        assert_eq!(out.diagnostics.images_rendered, 0);
        assert_eq!(pixel(&out.pixmap, 50, 50), (255, 255, 255));
    }

    #[test]
    fn lzw_image_renders_and_its_framing_anomaly_is_reported() {
        // LZW stays a BYTE-STREAM filter in the cascade (R23). This
        // stream starts straight at a literal with no ClearCode:
        // non-conformant, recovered, counted.
        //   'A' as a 9-bit code, then EndOfInformation (257).
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            "/Type /XObject /Subtype /Image /Width 1 /Height 1 \
             /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /LZWDecode",
            &[0x20, 0xC0, 0x40],
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.lzw_framing_anomalies, 1);
        // 'A' = 0x41 as a DeviceGray sample.
        assert_eq!(pixel(&out.pixmap, 50, 50), (0x41, 0x41, 0x41));
    }

    #[test]
    fn runlength_image_renders() {
        // §7.4.5, ~40 lines in-house, no dependency: 0x01 → two literal
        // bytes, 0xFF → two copies of 0x80, 0x80 → EOD.
        let (out, q) = quadrants(
            &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /RunLengthDecode"),
            b"\x01\x00\xFF\xFF\x80\x80",
            "",
        );
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(q[0], (0, 0, 0));
        assert_eq!(q[1], (255, 255, 255));
        assert_eq!(q[2], (0x80, 0x80, 0x80));
        assert_eq!(q[3], (0x80, 0x80, 0x80));
    }

    #[test]
    fn soft_masked_image_composites_its_alpha() {
        // §8.9.6 / §11.6.5.3, Pass 1.1 item 6.3. THE regression this
        // Pass exists to prevent: before it, this page rendered as a
        // solid black square because `/SMask` was recognized, counted,
        // and then ignored.
        //
        // A 2 x 2 all-black image with an `/SMask` of
        // `[0xFF, 0x00, 0xFF, 0x00]` — opaque, transparent, opaque,
        // transparent in sample order — over the white page. The
        // quadrant probes therefore alternate black and white, which no
        // opaque render can produce.
        let (doc, page) = doc_with_extra_objects(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            "/Resources << /XObject << /X1 5 0 R >> >>",
            &[
                (
                    5,
                    stream_object(
                        &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8 /SMask 6 0 R"),
                        &[0x00, 0x00, 0x00, 0x00],
                    ),
                ),
                (
                    6,
                    stream_object(
                        &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8"),
                        &[0xFF, 0x00, 0xFF, 0x00],
                    ),
                ),
            ],
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.images_masked, 1);
        assert_eq!(out.diagnostics.mask_applied.get("smask"), Some(&1));
        assert_eq!(out.diagnostics.images_mask_unsupported, 0);
        assert_eq!(pixel(&out.pixmap, 25, 25), (0, 0, 0), "sample 0: opaque");
        assert_eq!(
            pixel(&out.pixmap, 75, 25),
            (255, 255, 255),
            "sample 1: fully transparent, the white page must show through"
        );
        assert_eq!(pixel(&out.pixmap, 25, 75), (0, 0, 0), "sample 2: opaque");
        assert_eq!(
            pixel(&out.pixmap, 75, 75),
            (255, 255, 255),
            "sample 3: fully transparent"
        );
        // A composited mask is verified-correct volume, not a shortfall
        // — no note attaches (decision 006 §4.4's cried-wolf lesson).
        assert!(
            !out.diagnostics
                .image_notes
                .iter()
                .any(|n| n.contains("drawn opaque")),
            "a mask that WAS applied must not be reported as deferred: {:?}",
            out.diagnostics.image_notes
        );
    }

    #[test]
    fn image_dimensions_past_the_budget_are_decoded_reduced() {
        // ARCHITECTURE.md §10.1: Width/Height are attacker-controlled, and
        // the check happens BEFORE any allocation or decode. Over the
        // budget the image is decoded smaller and the reduction is noted.
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            "/Type /XObject /Subtype /Image /Width 65535 /Height 65535 \
             /ColorSpace /DeviceRGB /BitsPerComponent 8",
            b"\x00",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_unsupported, 0);
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert!(
            out.diagnostics
                .image_notes
                .iter()
                .any(|n| n.contains("65535x65535 image decoded at")
                    && n.contains("to fit the memory budget")),
            "{:?}",
            out.diagnostics.image_notes
        );
    }

    #[test]
    fn inline_image_ascii_hex_renders_through_the_same_path() {
        // §8.9.7: the BI/ID/EI parameters are "analogous to those in the
        // dictionary portion of an image XObject", already normalized
        // out of the Table 93/94 abbreviations by pdfcer-core — so this
        // exercises exactly the XObject image code with a different
        // source of bytes, plus the new ASCIIHexDecode.
        let (doc, page) = doc_with_content(
            &format!("q {FULL_PAGE_CM} BI /W 2 /H 2 /CS /G /BPC 8 /F /AHx ID 00FFFF40> EI Q"),
            "",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 25, 25), (0, 0, 0));
        assert_eq!(pixel(&out.pixmap, 75, 25), (255, 255, 255));
        assert_eq!(pixel(&out.pixmap, 75, 75), (0x40, 0x40, 0x40));
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.deferred_ops, 0);
    }

    #[test]
    fn inline_image_ascii85_renders() {
        // 00 FF FF 00 encodes to `!<<'!` (§7.4.3's base-85 relation).
        let (doc, page) = doc_with_content(
            &format!("q {FULL_PAGE_CM} BI /W 2 /H 2 /CS /G /BPC 8 /F /A85 ID !<<'!~> EI Q"),
            "",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 25, 25), (0, 0, 0));
        assert_eq!(pixel(&out.pixmap, 75, 25), (255, 255, 255));
        assert_eq!(pixel(&out.pixmap, 75, 75), (0, 0, 0));
        assert_eq!(out.diagnostics.images_rendered, 1);
    }

    #[test]
    fn inline_image_mask_uses_the_current_fill_colour() {
        let (doc, page) = doc_with_content(
            &format!(
                "q 0 0 1 rg {FULL_PAGE_CM} BI /W 2 /H 2 /IM true /D [1 0] /F /AHx ID 4080> EI Q"
            ),
            "",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(pixel(&out.pixmap, 75, 25), (0, 0, 255));
        assert_eq!(pixel(&out.pixmap, 25, 25), (255, 255, 255));
    }

    #[test]
    fn image_inside_a_form_is_counted_on_the_page() {
        // Nested diagnostics must MERGE: an operator looking at the
        // page's honesty report has to see what its forms did.
        let (doc, page) = doc_with_extra_objects(
            "/X1 Do",
            "/Resources << /XObject << /X1 5 0 R >> >>",
            &[
                (
                    5,
                    stream_object(
                        &form_dict(
                            "/BBox [0 0 100 100] /Resources << /XObject << /Im1 6 0 R >> >>",
                        ),
                        format!("q {FULL_PAGE_CM} /Im1 Do Q").as_bytes(),
                    ),
                ),
                (
                    6,
                    stream_object(
                        &image_dict("/ColorSpace /DeviceGray /BitsPerComponent 8"),
                        &[0x00, 0x00, 0x00, 0x00],
                    ),
                ),
            ],
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.forms_rendered, 1);
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(pixel(&out.pixmap, 50, 50), (0, 0, 0));
    }

    #[test]
    fn postscript_xobject_is_silently_ignored() {
        // §8.8.2 + §8.8.1: "PostScript XObjects should not be used", and
        // a conforming non-PostScript reader ignores them. That is
        // CORRECT behaviour, so it must not be counted as a shortfall.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            "/Type /XObject /Subtype /PS",
            b"% a PostScript fragment",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.deferred_ops, 0);
        assert_eq!(out.diagnostics.unknown_ops, 0);
        assert_eq!(out.diagnostics.tolerated, 0);
        assert_eq!(out.diagnostics.images_unsupported, 0);
    }

    #[test]
    fn form_with_empty_resources_is_not_an_oddity() {
        // §7.8.3: an empty `/Resources << >>` is a valid dictionary, unlike
        // an absent one, so it paints without a tolerated count.
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources << >>",
            b"0 0 0 rg 0 0 10 10 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.forms_rendered, 1);
        assert_eq!(out.diagnostics.tolerated, 0);
        assert_eq!(pixel(&out.pixmap, 5, 95), (0, 0, 0));
    }

    #[test]
    fn form_without_resources_is_tolerated() {
        let (doc, page) = doc_with_xobject(
            "/X1 Do",
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100]",
            b"0 0 0 rg 0 0 10 10 re f",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.forms_rendered, 1);
        assert_eq!(out.diagnostics.tolerated, 1);
        assert_eq!(pixel(&out.pixmap, 5, 95), (0, 0, 0));
    }

    #[test]
    fn do_with_an_unresolvable_name_is_tolerated() {
        // §8.8: spec-undefined. No-op plus a diagnostic, never a failed
        // page.
        let (doc, page) = doc_with_content("/Nope Do 0 0 0 rg 0 0 10 10 re f", "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(out.diagnostics.tolerated >= 1);
        assert_eq!(out.diagnostics.unknown_ops, 0);
        assert_eq!(pixel(&out.pixmap, 5, 95), (0, 0, 0));
    }

    #[test]
    fn bx_ex_silences_unknown_operators() {
        let (doc, page) = doc_with_content("BX 1 2 frob EX 3 4 nicate", "");
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.compat_skipped, 1);
        assert_eq!(out.diagnostics.unknown_ops, 1);
    }

    #[test]
    fn raster_size_guard_trips() {
        let (doc, page) = doc_with_content("", "");
        let e = render_page(&doc, &page, 1000.0).unwrap_err();
        assert!(matches!(e, RenderError::BadRasterSize { .. }));
    }

    // -----------------------------------------------------------------
    // The operator's layer override (`LayerVisibility`)
    // -----------------------------------------------------------------

    /// **Turning a layer ON that the document turns OFF paints it.**
    ///
    /// The direction that makes a Layers panel useful rather than
    /// decorative: the file says hide it, the operator says show it, and
    /// the operator wins for this render only — nothing in the document
    /// changes.
    #[test]
    fn an_override_can_show_a_layer_the_document_hides() {
        let (doc, page) = doc_with_oc_content(
            "/OC /oc1 BDC 0 0 0 rg 10 10 50 50 re f EMC",
            "/Order [5 0 R] /OFF [5 0 R]",
        );
        // Hiding NOTHING — which is what "turn every layer on" produces,
        // and is deliberately distinct from passing no override at all.
        let options = RenderOptions::default().with_layers(crate::LayerVisibility::hiding([]));
        let out = render_page_with(&doc, &page, 1.0, &options).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_some(),
            "an override that hides nothing must show a layer the document turned off"
        );
        assert_eq!(out.diagnostics.oc_sections_hidden, 0);
    }

    /// **Turning a layer OFF that the document leaves ON hides it.**
    #[test]
    fn an_override_can_hide_a_layer_the_document_shows() {
        let (doc, page) = doc_with_oc_content(
            "/OC /oc1 BDC 0 0 0 rg 10 10 50 50 re f EMC",
            "/Order [5 0 R]",
        );
        let options = RenderOptions::default()
            .with_layers(crate::LayerVisibility::hiding([ObjId::new(5, 0)]));
        let out = render_page_with(&doc, &page, 1.0, &options).unwrap();
        assert!(ink_bbox(&out.pixmap).is_none());
        assert_eq!(out.diagnostics.oc_sections_hidden, 1);
    }

    /// **The override REPLACES the document's configuration; it does
    /// not merge with it.**
    ///
    /// Two groups, one of which the document turns off. The override
    /// names only the OTHER one. If the two sets were unioned, nothing
    /// would paint; because the override replaces, the document's
    /// hidden group comes back and the override's goes away — the two
    /// squares swap.
    ///
    /// This is the contract `layer_state`'s module docs argue for, and
    /// it is worth a test rather than a comment because a merge is the
    /// intuitive implementation and would pass both tests above.
    #[test]
    fn an_override_replaces_the_documents_configuration_rather_than_merging() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties \
                  << /OCGs [5 0 R 6 0 R] /D << /OFF [5 0 R] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
                  /Resources << /Properties << /a 5 0 R /b 6 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                4,
                stream_object(
                    "",
                    b"/OC /a BDC 0 0 0 rg 5 5 20 20 re f EMC \
                      /OC /b BDC 0 0 0 rg 70 70 20 20 re f EMC",
                ),
            ),
            (5, b"<< /Type /OCG /Name (A) >>".to_vec()),
            (6, b"<< /Type /OCG /Name (B) >>".to_vec()),
        ];
        let (doc, page) = build_pdf(&objects);

        // The document alone: A hidden, B shown — ink only in the
        // upper-right (PDF y grows upward, so B's y=70 is near the top).
        let base = render_page(&doc, &page, 1.0).unwrap();
        let base_box = ink_bbox(&base.pixmap).expect("B must paint");

        // The override names B only. Under a UNION both would be hidden.
        let options = RenderOptions::default()
            .with_layers(crate::LayerVisibility::hiding([ObjId::new(6, 0)]));
        let out = render_page_with(&doc, &page, 1.0, &options).unwrap();
        let over_box = ink_bbox(&out.pixmap).expect(
            "A must paint under the override; if this is empty the sets were merged, not replaced",
        );
        assert_ne!(
            base_box, over_box,
            "the visible square must have CHANGED, not merely survived"
        );
        assert!(
            over_box.0 < base_box.0,
            "A sits left of B, so replacing the configuration moves the ink left"
        );
        assert_eq!(out.diagnostics.oc_sections_hidden, 1);
    }

    // -----------------------------------------------------------------
    // §8.11.3.2 — optional content in CONTENT STREAMS (BDC/EMC /OC)
    //
    // The half of §8.11 that was deferred through Pass 12.M2, when only
    // an annotation's /OC entry was honoured. Annotation /OC covers
    // pdfcer's OWN authored layers; content-stream /OC is how every CAD
    // exporter, and every "Layers" panel in a real drawing, works.
    // -----------------------------------------------------------------

    /// A one-page doc whose content stream is `content`, with one OCG
    /// (object 5) registered in `/OCProperties` under `d_config`, and
    /// reachable from the page's `/Properties` resource as `/oc1`.
    fn doc_with_oc_content(content: &str, d_config: &str) -> (Document, Page) {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                format!(
                    "<< /Type /Catalog /Pages 2 0 R /OCProperties \
                     << /OCGs [5 0 R] /D << {d_config} >> >> >>"
                )
                .into_bytes(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
                  /Resources << /Properties << /oc1 5 0 R >> >> >>"
                    .to_vec(),
            ),
            (4, stream_object("", content.as_bytes())),
            (5, b"<< /Type /OCG /Name (Layer 1) >>".to_vec()),
        ];
        build_pdf(&objects)
    }

    /// **Content inside an OFF layer is not drawn.**
    ///
    /// The base case, and the one the deferral cost: before this, every
    /// layer in a CAD drawing painted regardless of its state, so pdfcer
    /// showed construction geometry and title-block alternates that the
    /// producer had explicitly turned off.
    #[test]
    fn content_in_an_off_oc_section_is_not_painted() {
        let (doc, page) = doc_with_oc_content(
            "/OC /oc1 BDC 0 0 0 rg 10 10 50 50 re f EMC",
            "/Order [5 0 R] /OFF [5 0 R]",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_none(),
            "a filled rectangle inside an OFF /OC section must leave no ink"
        );
        assert_eq!(
            out.diagnostics.oc_sections_hidden, 1,
            "the page must be able to say WHY it is empty"
        );
    }

    /// The same content with the layer ON paints normally — the guard
    /// suppresses by layer state, not by the presence of `BDC`.
    #[test]
    fn content_in_an_on_oc_section_is_painted() {
        let (doc, page) = doc_with_oc_content(
            "/OC /oc1 BDC 0 0 0 rg 10 10 50 50 re f EMC",
            "/Order [5 0 R]",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(ink_bbox(&out.pixmap).is_some(), "an ON layer paints");
        assert_eq!(out.diagnostics.oc_sections_hidden, 0);
    }

    /// **A hidden section's CLIP still applies to what follows.**
    ///
    /// §8.11.3.1: hidden content "shall not be drawn", but the graphics
    /// state it establishes persists. Here the hidden section clips to
    /// the left half of the page and the VISIBLE rectangle after it
    /// spans the whole width — so if the clip were skipped along with
    /// the paint, ink would appear on the right.
    ///
    /// This is the test that distinguishes "do not draw it" from "do not
    /// run it", and getting it wrong makes a page's LAYOUT depend on
    /// layer state — the one thing a layer toggle must never do.
    #[test]
    fn a_hidden_sections_clip_still_applies_to_later_visible_content() {
        let (doc, page) = doc_with_oc_content(
            "/OC /oc1 BDC 0 0 50 100 re W n EMC 0 0 0 rg 0 0 100 100 re f",
            "/Order [5 0 R] /OFF [5 0 R]",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        let bbox = ink_bbox(&out.pixmap).expect("the visible fill must paint");
        assert!(
            bbox.2 <= 51,
            "the hidden section's clip must still bound the visible fill; \
             ink reached x={} which means the clip was skipped with the paint",
            bbox.2
        );
    }

    /// **A nested section inside a hidden one cannot un-hide itself.**
    ///
    /// Visibility is not a stack of independent answers: §8.11.3.1 says
    /// hidden content shall not be drawn, and an ON group nested inside
    /// an OFF one is still inside an OFF one. The inner `EMC` must
    /// restore "hidden", not "visible".
    #[test]
    fn an_on_section_nested_inside_an_off_one_stays_hidden() {
        let (doc, page) = doc_with_oc_content(
            "/OC /oc1 BDC /Span /oc1 BDC 0 0 0 rg 10 10 50 50 re f EMC \
             0 0 0 rg 60 60 30 30 re f EMC",
            "/Order [5 0 R] /OFF [5 0 R]",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_none(),
            "nothing inside an OFF section paints, at any nesting depth"
        );
    }

    /// **A non-`/OC` `BDC` still balances the stack.**
    ///
    /// If `/Span` and friends were not pushed, their `EMC` would close
    /// the enclosing `/OC` section instead — un-hiding the rest of the
    /// page from the middle of a hidden layer. Tagged PDFs mix these
    /// constantly, so this is the common case, not a corner one.
    #[test]
    fn a_non_oc_marked_content_level_does_not_close_the_oc_section() {
        let (doc, page) = doc_with_oc_content(
            "/OC /oc1 BDC /Span << /ActualText (x) >> BDC EMC 0 0 0 rg 10 10 50 50 re f EMC",
            "/Order [5 0 R] /OFF [5 0 R]",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_none(),
            "the /Span EMC must close the /Span, not the /OC section"
        );
    }

    /// **A surplus `EMC` does not un-hide an open section.**
    ///
    /// Malformed streams are real. Underflowing the hidden depth would
    /// make a stray operator reveal content the producer turned off,
    /// which is the worse of the two failure directions.
    #[test]
    fn a_surplus_emc_does_not_reveal_hidden_content() {
        let (doc, page) = doc_with_oc_content(
            "EMC /OC /oc1 BDC 0 0 0 rg 10 10 50 50 re f EMC",
            "/Order [5 0 R] /OFF [5 0 R]",
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(ink_bbox(&out.pixmap).is_none());
        assert!(
            out.diagnostics.tolerated >= 1,
            "the unmatched EMC is tolerated, and counted"
        );
    }

    /// **A `/Properties` entry that is not an indirect reference shows.**
    ///
    /// §8.11.3.2 requires the operand to name an indirect object,
    /// because visibility is keyed on object identity. A direct
    /// dictionary has no identity to key on, so pdfcer cannot classify it
    /// — and shows it. Content shown by mistake is visible and therefore
    /// arguable; content hidden by mistake is missing with nothing on
    /// screen to suggest it.
    #[test]
    fn an_unclassifiable_oc_property_shows_rather_than_hides() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties \
                  << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
                  /Resources << /Properties << /oc1 << /Type /OCG /Name (direct) >> >> >> >>"
                    .to_vec(),
            ),
            (
                4,
                stream_object("", b"/OC /oc1 BDC 0 0 0 rg 10 10 50 50 re f EMC"),
            ),
            (5, b"<< /Type /OCG /Name (Layer 1) >>".to_vec()),
        ];
        let (doc, page) = build_pdf(&objects);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_some(),
            "an /OC pdfcer cannot resolve to an object must not silently hide content"
        );
        assert!(out.diagnostics.tolerated >= 1, "and it is counted");
    }

    /// **An image XObject inside a hidden section is not drawn.**
    ///
    /// This shipped BROKEN. The first cut of optional content gated the
    /// path blit and the glyph blit and nothing else, so an image inside
    /// a hidden `/OC` section painted normally — and `do_xobject`'s own
    /// comment claimed the visibility of the enclosing section was
    /// ORed in, which was true only of the FORM branch.
    ///
    /// The image here carries **no `/OC` of its own**, which is the
    /// whole point: its hiddenness can only come from the section it sits
    /// in. An image with its own OFF `/OC` was already handled and would
    /// have passed while this failed.
    ///
    /// §8.11.3.1's "shall not be drawn" is not media-typed.
    #[test]
    fn an_image_inside_a_hidden_section_is_not_drawn() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties \
                  << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << \
                  /Properties << /oc1 5 0 R >> /XObject << /Im0 6 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                4,
                stream_object("", b"/OC /oc1 BDC q 50 0 0 50 10 10 cm /Im0 Do Q EMC"),
            ),
            (5, b"<< /Type /OCG /Name (Layer 1) >>".to_vec()),
            (
                6,
                stream_object(
                    "/Type /XObject /Subtype /Image /Width 1 /Height 1 \
                     /ColorSpace /DeviceGray /BitsPerComponent 8",
                    &[0u8],
                ),
            ),
        ];
        let (doc, page) = build_pdf(&objects);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_none(),
            "an image with no /OC of its own is still hidden by the section it is drawn inside"
        );
    }

    /// **An INLINE image inside a hidden section is not drawn either.**
    ///
    /// `BI`/`ID`/`EI` has no XObject dictionary, so it has no `/OC` to
    /// consult and can *only* be hidden by its enclosing section. It was
    /// the least gated path of all — the XObject branch at least checked
    /// the XObject's own `/OC`, and this one checked nothing.
    #[test]
    fn an_inline_image_inside_a_hidden_section_is_not_drawn() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties \
                  << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
                  /Resources << /Properties << /oc1 5 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                4,
                stream_object(
                    "",
                    b"/OC /oc1 BDC q 50 0 0 50 10 10 cm \
                      BI /W 1 /H 1 /CS /G /BPC 8 ID \x00 EI Q EMC",
                ),
            ),
            (5, b"<< /Type /OCG /Name (Layer 1) >>".to_vec()),
        ];
        let (doc, page) = build_pdf(&objects);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_none(),
            "an inline image has no /OC of its own, so the section is the only thing that can hide it"
        );
    }

    /// The same inline image with the layer ON still paints — so the
    /// gate above is suppressing by layer state and has not simply
    /// broken inline images.
    ///
    /// Worth its own test rather than an inverted assertion: "nothing
    /// painted" passes just as well when the fixture never painted at
    /// all, and an inline image assembled by hand is exactly the kind of
    /// fixture that can silently fail to draw.
    #[test]
    fn the_same_inline_image_paints_when_its_layer_is_on() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties \
                  << /OCGs [5 0 R] /D << >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
                  /Resources << /Properties << /oc1 5 0 R >> >> >>"
                    .to_vec(),
            ),
            (
                4,
                stream_object(
                    "",
                    b"/OC /oc1 BDC q 50 0 0 50 10 10 cm \
                      BI /W 1 /H 1 /CS /G /BPC 8 ID \x00 EI Q EMC",
                ),
            ),
            (5, b"<< /Type /OCG /Name (Layer 1) >>".to_vec()),
        ];
        let (doc, page) = build_pdf(&objects);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_some(),
            "the fixture must actually paint, or the hidden-case test above proves nothing"
        );
    }

    /// **An image XObject carrying its own OFF `/OC` is not drawn**
    /// (§8.11.3.3, the XObject half — deferred alongside the
    /// content-stream half until now).
    #[test]
    fn an_image_xobject_on_an_off_layer_is_not_drawn() {
        let objects: Vec<(u32, Vec<u8>)> = vec![
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /OCProperties \
                  << /OCGs [5 0 R] /D << /OFF [5 0 R] >> >> >>"
                    .to_vec(),
            ),
            (
                2,
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
            ),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R \
                  /Resources << /XObject << /Im0 6 0 R >> >> >>"
                    .to_vec(),
            ),
            (4, stream_object("", b"q 50 0 0 50 10 10 cm /Im0 Do Q")),
            (5, b"<< /Type /OCG /Name (Layer 1) >>".to_vec()),
            (
                6,
                stream_object(
                    "/Type /XObject /Subtype /Image /Width 1 /Height 1 \
                     /ColorSpace /DeviceGray /BitsPerComponent 8 /OC 5 0 R",
                    &[0u8],
                ),
            ),
        ];
        let (doc, page) = build_pdf(&objects);
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert!(
            ink_bbox(&out.pixmap).is_none(),
            "an image XObject whose own /OC is OFF must not be drawn"
        );
        assert_eq!(out.diagnostics.oc_sections_hidden, 1);
    }

    #[cfg(feature = "jxl")]
    #[test]
    fn jxl_draws_with_no_colour_space_and_is_disclosed_as_nonstandard() {
        let (doc, page) = doc_with_xobject(
            &format!("q {FULL_PAGE_CM} /X1 Do Q"),
            "/Type /XObject /Subtype /Image /Width 2 /Height 2 /Filter /JXLDecode",
            crate::jxl_fixtures::JXL_RGB_2X2,
        );
        let out = render_page(&doc, &page, 1.0).unwrap();
        assert_eq!(out.diagnostics.images_rendered, 1);
        assert_eq!(out.diagnostics.jxl_nonstandard_images, 1);
        assert!(
            out.diagnostics
                .image_notes
                .iter()
                .any(|n| n.contains("JXLDecode")),
            "{:?}",
            out.diagnostics.image_notes
        );
        let red = pixel(&out.pixmap, 25, 25);
        let white = pixel(&out.pixmap, 75, 75);
        assert!(red.0 > 200 && red.1 < 60 && red.2 < 60, "{red:?}");
        assert_eq!(white, (255, 255, 255));
    }
}
