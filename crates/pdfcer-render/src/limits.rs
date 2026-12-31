//! Raster size limits and the colorant-buffer (subtractive page) budget.

use super::*;

/// Maximum pixmap edge, in pixels (pdfcer policy, `ARCHITECTURE.md`
/// §10.1): bounds the raster allocation. 16,384 px of RGBA is exactly
/// **1.00 GiB**, which is where the number comes from — memory grows as the
/// **square** of the edge, so this is not a round number that could simply be
/// raised.
///
/// # Its original justification was wrong, and how it was wrong is useful
///
/// This doc comment used to end: *"16,384 px covers a 14,400-unit (200-inch,
/// Annex C max) page edge at 80+ DPI — **beyond any plausible viewing zoom at
/// Pass 1**."*
///
/// The arithmetic was right and the conclusion was not, because it reasoned
/// about **pages** when the operator zooms into **regions**. Bounding
/// `page_edge × scale` makes this constant a *zoom ceiling*, and one that gets
/// **tighter the larger the sheet**:
///
/// | sheet | longest edge | max zoom @ 2× DPR |
/// |---|---:|---:|
/// | A4 portrait | 842 pt | 9.7× |
/// | A3 | 1191 pt | 6.9× |
/// | **A1 landscape** | 2384 pt | **3.4×** |
/// | A0 | 3370 pt | 2.4× |
///
/// That is backwards for drafting review: the big sheets carry the detail
/// worth magnifying. It was found by the `pdfcer-gui` session building a viewer
/// against this crate, against the operator's requirement *"I want to be able
/// to zoom in as much as feasibly possible."*
///
/// **The fix was not a bigger number** — reaching 6.9× on A1 would cost 4 GiB
/// per open page — **but [`render_page_region`]**, which makes this constant
/// bound the *returned pixmap* instead, at which point 16,384 is generous and
/// memory becomes a function of viewport area rather than of zoom.
///
/// The lesson worth carrying past this constant: a guard justified by *"beyond
/// any plausible X"* is a **prediction about use**, not a fact about the
/// format, and it should be re-read whenever the use changes.
pub const MAX_PIXMAP_EDGE: u32 = 16 * 1024;

/// The deepest magnification (device pixels per point; zoom % = scale × 100)
/// at which a region render is **measured to place content within 0.5 px**
/// of [`crate::RegionGeometry::page_to_device`].
///
/// A **floor, not a ceiling**: pdfcer does not refuse above it. It is the
/// number a caller that wants a deterministic hand-off point (stop zooming,
/// switch strategy) can use without inventing one.
///
/// # What the number rests on
///
/// Geometry on the deep route is laid relative to the user-space preimage of
/// pixmap pixel `(0, 0)` and mapped in `f64` (§8.3.2.3 default user space,
/// §8.3.4 CTM), so the `f32` handed to `tiny_skia` is never larger than the
/// raster. `tests/deep_zoom_corner_stays_put.rs` places a fill, clip,
/// stroke, image sample boundary, glyph and annotation appearance corner
/// 5, 50 and 500 pt from the content's own origin on a 3370 × 2384 pt sheet
/// and measures 0.0 px error at every scale from 10^4 to 10^10;
/// `examples/deep_zoom_pixels.rs --bisect` finds page-wide fills correct to
/// just under 10^12 on E-size, A1 and A4.
///
/// # Above it, and the one exception
///
/// Above it a render still returns pixels; no panic is expected, and if the
/// rasteriser does panic the caller gets [`RenderError::RasterizerLimit`],
/// never an unwinding thread. **Shading boundaries** (`sh`, shading
/// patterns: an `/Extend false` end, a type 1 `/Domain` edge, a mesh patch
/// edge) are re-laid relative to the same origin in `f64` but evaluated in
/// `f32`, so their position is off by up to an `f32` ulp of the shading's
/// own extent `d` times the scale (about `d × 6e-8 × scale` px). Measured
/// 0 px wherever `d × scale ≤ 10^6`; for `d = 500 pt`, 1 px at 10^5 and
/// 6 to 18 px at 10^6. They are not covered by this bound.
pub const MAX_GUARANTEED_REGION_SCALE: f32 = 10_000_000_000.0;

/// Bytes of storage each pixel of the **subtractive compositing buffer**
/// costs: four colorant planes plus alpha.
///
/// Taken from the buffer's own element type rather than restated, so a
/// change to that type cannot desynchronise this constant from the
/// arithmetic it describes. **20 bytes** today (`f32` × 5).
///
/// Published because a caller sizing a raster needs the cost per pixel to
/// predict the ceiling — but prefer [`will_composite_in_cmyk`], which asks
/// the actual question and does the arithmetic here, where it cannot rot.
pub const CMYK_BYTES_PER_PIXEL: usize = cmyk_buffer::BYTES_PER_PIXEL;

/// The default ceiling on a single subtractive compositing buffer, in bytes.
///
/// At [`CMYK_BYTES_PER_PIXEL`] this permits **13,421,772 pixels** — a
/// US-Letter page to roughly 379 DPI, or A4 to about 518 % zoom, in one
/// pass. Past it the raster is composited in row bands that each fit
/// (`Diagnostics::cmyk_bands`); only a raster whose single row exceeds it
/// composites in sRGB instead and **says so** (`cmyk_buffer_refused`).
///
/// # This is a default, not a limit
///
/// [`RenderOptions::with_max_cmyk_buffer_bytes`] overrides it, and
/// pdfcer-core's `Settings::max_cmyk_buffer_bytes` is where the
/// operator's persisted choice arrives from. The ceiling exists because
/// `ARCHITECTURE.md` §10 forbids an **untrusted-input-sized** allocation
/// without one — page dimensions come from the file — and an operator who
/// names a number is not untrusted input. So there is deliberately no cap on
/// the override, exactly as `max_zoom_percent` has none.
///
/// Raising it costs memory **and time**: compositing in ink measured roughly
/// 50 % slower than compositing on screen at the same pixel count. Whole-page
/// A4 at the end of the [`MAX_PIXMAP_EDGE`] tier (1946 %) would want ~3.8 GB
/// of buffer; a square 16,384² raster, ~5.4 GB.
///
/// **And this bounds ONE buffer, not the render.** A transparency group gets
/// a page-sized child, a sibling group reuses a retained spare, and a
/// knockout group also holds a full copy of its initial backdrop — so peak
/// resident memory is up to roughly **4×** this on a page with nested
/// transparency. That is the number a shell should put beside the setting.
pub const DEFAULT_MAX_CMYK_BUFFER_BYTES: usize = cmyk_buffer::DEFAULT_MAX_CMYK_BUFFER_BYTES;

/// How many pixels a subtractive compositing buffer may cover under
/// `max_bytes`, where `None` means [`DEFAULT_MAX_CMYK_BUFFER_BYTES`].
///
/// The argument is `Option<usize>` so that it takes
/// pdfcer-core's `Settings::max_cmyk_buffer_bytes` verbatim: a
/// caller never has to decide what "unset" means, because the answer lives
/// here.
///
/// ```
/// # use pdfcer_render::{max_cmyk_composite_pixels, DEFAULT_MAX_CMYK_BUFFER_BYTES};
/// assert_eq!(max_cmyk_composite_pixels(None), 13_421_772);
/// assert_eq!(
///     max_cmyk_composite_pixels(Some(DEFAULT_MAX_CMYK_BUFFER_BYTES)),
///     max_cmyk_composite_pixels(None)
/// );
/// // Doubling the ceiling doubles the pixels — the relation is linear.
/// assert_eq!(max_cmyk_composite_pixels(Some(40)), 2);
/// ```
#[must_use]
pub const fn max_cmyk_composite_pixels(max_bytes: Option<usize>) -> u64 {
    let bytes = match max_bytes {
        Some(b) => b,
        None => DEFAULT_MAX_CMYK_BUFFER_BYTES,
    };
    (bytes / CMYK_BYTES_PER_PIXEL) as u64
}

/// Would a raster of `width_px × height_px` composite in ink in ONE pass?
///
/// A `false` no longer means sRGB: a raster past the ceiling is composited
/// in row bands that each fit, still in ink, at the cost of one
/// interpretation per band (`Diagnostics::cmyk_bands`). Only a raster whose
/// single row exceeds the ceiling falls back to sRGB and says so
/// (`cmyk_buffer_refused`). A shell choosing a raster tier for speed asks
/// this; one asking about colour correctness can rely on banding.
///
/// **This is the question a caller actually has**, which is why it is a
/// function rather than a constant to divide by: a shell choosing between a
/// whole-page raster and a region raster needs to know whether the choice
/// changes the colours, and hiding the arithmetic here means a change to
/// [`CMYK_BYTES_PER_PIXEL`] cannot leave a second copy of it behind.
///
/// `max_bytes` is `None` for the built-in default — see
/// [`max_cmyk_composite_pixels`].
///
/// # What a `true` does and does not promise
///
/// It promises the **ceiling** does not refuse this size. It is not an
/// allocation: a machine that cannot find the memory still refuses, and
/// still discloses it the same way. And it says nothing about whether the
/// page *wants* ink — a page whose group declares no subtractive blending
/// space composites on screen at every size, correctly (§8.6.6.4).
///
/// ```
/// # use pdfcer_render::will_composite_in_cmyk;
/// // A4 (595 x 842 pt) at 5.17x — 13.39 M px, inside the default ceiling.
/// assert!(will_composite_in_cmyk(3076, 4353, None));
/// // A4 at 5.18x — 13.44 M px, past it.
/// assert!(!will_composite_in_cmyk(3082, 4362, None));
/// // ...and inside it again once the operator pays for a bigger buffer.
/// assert!(will_composite_in_cmyk(3082, 4362, Some(512 * 1024 * 1024)));
/// ```
#[must_use]
pub const fn will_composite_in_cmyk(
    width_px: u32,
    height_px: u32,
    max_bytes: Option<usize>,
) -> bool {
    if width_px == 0 || height_px == 0 {
        return false;
    }
    (width_px as u64) * (height_px as u64) <= max_cmyk_composite_pixels(max_bytes)
}

/// Whether a page will composite **in ink**, and where that answer came from
/// (`Pass 296.4`).
///
/// Returned by [`page_composites_in_ink`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageInk {
    /// `true` when the page group's blending colour space is subtractive —
    /// `DeviceCMYK`, `Separation`, `DeviceN`, or a four-component `ICCBased`
    /// resolved through its `/Alternate` (§11.3.4).
    pub composites_in_ink: bool,
    /// Which clause supplied the answer. **Disclosure, never behaviour** —
    /// see [`BlendSpaceFrom`].
    pub source: BlendSpaceFrom,
}

/// Ask whether a page composites in ink **before rendering it** (`Pass 296.4`).
///
/// # Why this exists
///
/// The consuming shell needs the answer to decide what to do, and the only
/// way to get it was to render the page once and read
/// [`Diagnostics::cmyk_buffer_engaged`] `||` `cmyk_buffer_refused` afterwards.
/// That inference is sound — it is the union that means "this page wanted
/// ink" — and it costs a full render to ask a question the page's own
/// dictionary answers. `page_blend_space` had the answer and was
/// `pub(crate)`.
///
/// # It is the SAME computation the renderer runs, not a second one
///
/// This calls `interpret::page_blend_space` with the policy out of the
/// `options` you pass, so the answer is the one a render with those same
/// options would reach. Asking with different options is asking a different
/// question, and that is why `options` is a parameter rather than a default:
/// `page_blend_space_source` is exactly the setting that can change it.
///
/// It also honours the annotation scope the same way the renderer does — a
/// scope that paints no page content has no page group to have a blending
/// space, and annotations composite in sRGB either way.
///
/// # This is the SPACE question, not the BUDGET question
///
/// A page can declare `DeviceCMYK` and still be composited in sRGB, because
/// the colorant buffer costs 20 bytes per pixel and a large page exceeds the
/// ceiling — at which point the render **says so** (`cmyk_buffer_refused`)
/// rather than pretending. [`will_composite_in_cmyk`] is that half, and it
/// needs pixel dimensions this function deliberately does not take.
///
/// So: `page_composites_in_ink(..).composites_in_ink &&
/// will_composite_in_cmyk(w, h, budget)` is "the buffer will actually be
/// engaged". This function alone is "the page asked for ink", which is the
/// one that survives a change of zoom.
pub fn page_composites_in_ink(
    doc: &DocumentView<'_>,
    page: &Page,
    options: &RenderOptions,
) -> PageInk {
    if !options.effective_annotation_scope().paints_page_content() {
        return PageInk {
            composites_in_ink: false,
            source: BlendSpaceFrom::DeviceNative,
        };
    }
    // The diagnostics this collects are the colour-resolution ones from
    // reading the group's `/CS`; they belong to the render that will follow,
    // not to the question, so they are dropped here rather than half-reported
    // out of a call that painted nothing.
    let mut diag = color::ColorDiagnostics::default();
    let (space, source) = interpret::page_blend_space(
        doc,
        page.id,
        &page.resources,
        &mut diag,
        options.policy().page_blend_space_source,
    );
    PageInk {
        composites_in_ink: matches!(space, compositor::BlendSpace::Subtractive),
        source,
    }
}
