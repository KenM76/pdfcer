//! The public render entry points and what they return.

use super::*;

/// A rendered page: pixels plus the honesty report.
#[derive(Debug)]
pub struct RenderedPage {
    /// The rasterized page, RGBA (premultiplied, as `tiny_skia` stores it).
    ///
    /// **White-backed by default** — every pixel opaque — and see-through
    /// where nothing was painted when the render asked for
    /// [`PageBackdrop::Transparent`] (`Pass 248.0`). Which one this is
    /// follows from the [`RenderOptions`] the caller passed; the struct
    /// does not repeat it, because a copy of an input is a second place
    /// for the fact to go stale.
    pub pixmap: Pixmap,
    /// What was NOT fully rendered (module docs).
    pub diagnostics: Diagnostics,
}

/// Rasterize one page of a **loaded file** at `scale` device pixels per
/// user-space unit (`scale = dpi / 72.0`; `1.0` ≈ 72 DPI).
///
/// A thin wrapper over [`render_page_view`] with `doc.view()` — see that
/// function for what the distinction buys and why this signature was kept.
///
/// # Errors
///
/// [`RenderError`] — content decode failures or a raster size outside
/// the guard. Deferred/unknown operators are NOT errors; they are
/// diagnostics (module docs).
pub fn render_page(doc: &Document, page: &Page, scale: f32) -> Result<RenderedPage, RenderError> {
    render_page_view(&doc.view(), page, scale)
}

/// Rasterize one page of a loaded file with caller-supplied options.
///
/// A thin wrapper over [`render_page_with_view`] with `doc.view()`.
///
/// # Errors
///
/// As [`render_page`].
pub fn render_page_with(
    doc: &Document,
    page: &Page,
    scale: f32,
    options: &RenderOptions,
) -> Result<RenderedPage, RenderError> {
    render_page_with_view(&doc.view(), page, scale, options)
}

/// Rasterize one page of **whatever document view the caller hands over**
/// — a loaded file, or an editing session with its unsaved edits applied.
///
/// A [`DocumentView`] carries both halves a renderer needs (decision 018):
/// the object graph and the byte source its stream spans resolve against,
/// so an editing session's staged appearance and content streams resolve
/// out of its staging buffer rather than off the end of the base file. The
/// `&Document` entry points ([`render_page`], [`render_page_with`]) are
/// wrappers over these.
///
/// # Errors
///
/// As [`render_page`].
pub fn render_page_view(
    view: &DocumentView<'_>,
    page: &Page,
    scale: f32,
) -> Result<RenderedPage, RenderError> {
    render_page_with_view(view, page, scale, &RenderOptions::default())
}

/// Rasterize one page of a document view with caller-supplied options —
/// currently the [`FontEnvironment`], i.e. the substitute faces available
/// to any font in the document that carries no embedded program (decision
/// 004 §6.3).
///
/// This is the seam through which a shell hands the renderer a system
/// face it discovered — a CJK font, or a user's explicit override.
/// `pdfcer-render` itself never enumerates, opens, or reads a font
/// (rule R19), which is what makes the same document render to the same
/// pixels on a CI runner, a developer laptop, and the WASM fork.
///
/// See [`render_page_view`] for the view-vs-document distinction.
///
/// # Errors
///
/// As [`render_page`].
pub fn render_page_with_view(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    options: &RenderOptions,
) -> Result<RenderedPage, RenderError> {
    render_impl(doc, page, scale, None, options)
}

/// Rasterize a **sub-rectangle** of a page, so a viewer at high
/// magnification pays for the pixels it is showing rather than for the whole
/// sheet.
///
/// `region` is in **page space, pre-scale** — the same coordinate system as
/// [`Page::crop_box`], y-up. The returned pixmap covers exactly that region at
/// `scale`, and [`MAX_PIXMAP_EDGE`] then guards **the region** rather than the
/// page.
///
/// # Why this exists, and what it changes
///
/// Every other entry point rasterises the whole page, so the pixmap edge is
/// `page_edge × scale` and [`MAX_PIXMAP_EDGE`] silently becomes a **zoom
/// ceiling that gets tighter the larger the sheet** — backwards for drafting
/// review, where the big sheets carry the detail worth magnifying. On an A1
/// landscape sheet at 2× device pixel ratio that ceiling is **3.4×**; on the
/// A3 sheet the measurements were taken from, **6.9×**.
///
/// Raising the constant does not fix it: a whole-page RGBA pixmap grows as the
/// **square** of the edge, and 16,384 px is not arbitrary — it is exactly
/// 1.00 GiB. Reaching 6.9× on that sheet would cost 4 GiB per open page. With
/// a region, memory is a function of **viewport area** and stops scaling with
/// zoom altogether.
///
/// # The cost model, measured — read this before building tiles on it
///
/// A region render still **interprets the whole content stream**. There is no
/// display-list cache and no parse-once/fill-many seam; this function shares
/// [`render_page_with_view`]'s implementation exactly, differing only in the
/// pixmap size and a translation on the base CTM.
///
/// What makes it worth having anyway is that `tiny_skia` culls geometry
/// outside the pixmap cheaply, so the expensive half — anti-aliased span
/// filling — is paid only for the region. On a dense A3 CAD drawing
/// (148,517 paints, 24,128 clip ops) the measured figures are in
/// `docs/render-region-measurements.md`.
///
/// **The consequence for a tiled strategy is the important part:** because
/// interpretation is re-paid per call, N tiles cost N × the interpretation.
/// A 3×3 ring is **not** free. Prefer one region covering the viewport over
/// nine tiles covering the same area, and treat tiling as a mechanism for
/// *bounding memory*, not for *saving time*.
///
/// # Errors
///
/// [`RenderError::BadRasterSize`] if the region is empty or its raster exceeds
/// [`MAX_PIXMAP_EDGE`].
///
/// [`RenderError::RasterizerLimit`] if the rasteriser panics — a **refusal,
/// not an unwinding thread**. See [`MAX_GUARANTEED_REGION_SCALE`] for how deep
/// a region render is measured pixel-exact.
///
/// Otherwise as [`render_page`].
pub fn render_page_region(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    region: pdfcer_model::page_tree::Rect,
    options: &RenderOptions,
) -> Result<RenderedPage, RenderError> {
    render_impl(doc, page, scale, Some(region), options)
}

/// The single rasterisation path, whole-page and region alike.
///
/// Shared deliberately rather than copied: a second implementation would be a
/// second place for the annotation z-order, the cancellation contract, the
/// `FormFieldsOnly` scope rule and the `contents_unresolved` carry-through to
/// drift. The ONLY difference a region makes is the pixmap size and a
/// translation on the base CTM — everything downstream is handed a CTM and a
/// pixmap and neither knows nor cares which it got.
fn render_impl(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    region: Option<pdfcer_model::page_tree::Rect>,
    options: &RenderOptions,
) -> Result<RenderedPage, RenderError> {
    // The rasteriser's arithmetic is caught here, and this is the ONLY
    // `catch_unwind` in the crate.
    //
    // A panic in a worker thread does not kill the process: the window stays
    // up, the event loop keeps running, and every trace line a liveness check
    // greps for has already been written. That failure shape -- a dead worker
    // behind a live window -- is invisible from outside, which is how this
    // survived until a shell grew a thread-panic guard and reported it.
    //
    // `AssertUnwindSafe` is honest rather than convenient: everything this
    // closure builds (the pixmap, the interpreter state) is created inside it
    // and dropped on the way out, so there is no half-mutated value for a
    // caller to observe. `doc` and `options` are shared references the
    // closure only reads.
    //
    // The default panic hook is NOT silenced. The panic still prints and
    // still carries its backtrace under `RUST_BACKTRACE`; this converts the
    // OUTCOME into a refusal without deleting the diagnosis. A future reader
    // tempted to add a hook here should remember that the point is to stop
    // losing the worker, not to stop hearing about it.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // A region cuts its edges on the page raster's lattice, so a tile
        // reassembles into the whole page byte for byte.
        let anchor = region
            .and_then(|r| region_base_geometry(page, scale, r))
            .map_or((0.0, 0.0), |g| {
                region_lattice_anchor(page.crop_box, page.rotate, effective_scale(page, scale), &g)
            });
        let k = options.edge_antialiasing.pixel_factor();
        if k > 1 {
            let mut fine = options.clone();
            fine.ink_probe = options.ink_probe.map(|p| supersample::fine_probe(k, p));
            let f = f64::from(k);
            let (w, h, ..) = raster_geometry(page, scale, region)?;
            if let Some(tiles) = supersample::tile_plan(k, w, h, options) {
                return device_clip::with_lattice_anchor((anchor.0 * f, anchor.1 * f), || {
                    supersample::render_tiled(doc, page, scale, region, &fine, &tiles)
                });
            }
            let rendered = device_clip::with_lattice_anchor((anchor.0 * f, anchor.1 * f), || {
                render_impl_rasterize(doc, page, scale, region, None, &fine)
            })?;
            return supersample::finish(rendered, k, options.ink_probe);
        }
        device_clip::with_lattice_anchor(anchor, || {
            render_impl_rasterize(doc, page, scale, region, None, options)
        })
    })) {
        Ok(result) => result,
        Err(payload) => Err(RenderError::RasterizerLimit {
            scale,
            panic_message: panic_text(&payload),
        }),
    }
}

/// The panic payload as a sentence, for a log line.
///
/// `catch_unwind` hands back `Box<dyn Any>`, which in practice holds a
/// `&'static str` or a `String` and in principle holds neither — the third
/// case is spelled out rather than papered over with an `unwrap`, because a
/// panic while reporting a panic is the one way this guard could make things
/// worse than the crash it replaced.
pub(crate) fn panic_text(payload: &Box<dyn std::any::Any + Send>) -> String {
    payload.downcast_ref::<&'static str>().map_or_else(
        || {
            payload.downcast_ref::<String>().map_or_else(
                || "the rasterizer panicked with a payload that is not text".to_owned(),
                Clone::clone,
            )
        },
        |s| (*s).to_owned(),
    )
}

/// [`render_impl`] without the panic guard — everything that actually
/// rasterises. Split out solely so the guard has one thing to wrap; see
/// [`render_impl`] for why the guard exists.
pub(crate) fn render_impl_rasterize(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    region: Option<pdfcer_model::page_tree::Rect>,
    band: Option<banding::Band>,
    options: &RenderOptions,
) -> Result<RenderedPage, RenderError> {
    let (width, height, base_ctm, base_ctm64) = raster_geometry(page, scale, region)?;
    // Supersampled: the whole fine raster, scaled before any band is cut
    // from it, so band rows are fine rows (`supersample`).
    let (width, height, base_ctm, base_ctm64) = if options.edge_antialiasing.pixel_factor() > 1 {
        supersample::fine_geometry(
            options.edge_antialiasing.pixel_factor(),
            width,
            height,
            base_ctm64,
        )?
    } else {
        (width, height, base_ctm, base_ctm64)
    };
    let (width, height, base_ctm, base_ctm64) = match band {
        None => (width, height, base_ctm, base_ctm64),
        Some(b) => {
            let (ctm, ctm64) = b.ctm(base_ctm64);
            (b.cols, b.rows, ctm, ctm64)
        }
    };
    let first = rasterize_at(
        doc,
        page,
        scale,
        region,
        band,
        options,
        (width, height, base_ctm, base_ctm64),
    )?;
    // A spot plane the ceiling refused is re-rendered in bands that hold
    // every plane, so the spot keeps its own ink (§8.6.6.4, §11.7.4).
    let replan = band
        .is_none()
        .then(|| banding::replan_for_spots(width, height, options, &first.diagnostics))
        .flatten();
    match replan.and_then(|bands| Some((bands, Pixmap::new(width, height)?))) {
        Some((bands, full)) => {
            drop(first);
            banding::render_bands(doc, page, scale, region, options, &bands, full)
        }
        None => Ok(first),
    }
}

/// The output raster's size and base CTM: the page, or `region` of it.
pub(crate) fn raster_geometry(
    page: &Page,
    scale: f32,
    region: Option<pdfcer_model::page_tree::Rect>,
) -> Result<(u32, u32, Transform, gstate::Mat64), RenderError> {
    let (page_w, page_h, page_ctm) = page_device_geometry(page, scale);
    // `base_ctm64` is the one the interpreter composes `cm` against;
    // `base_ctm` is the narrowed copy every `tiny_skia` call takes. They
    // are produced together and must not be derived from each other in
    // the wrong direction -- widening the `f32` back to `f64` would carry
    // its rounding forward and is exactly the bug this pair removes.
    let (width, height, base_ctm, base_ctm64) = match region {
        None => (page_w, page_h, page_ctm, gstate::Mat64::from_f32(page_ctm)),
        Some(r) => {
            // `region_base_geometry`, not `region_device_geometry` +
            // `post_translate`. The two agree exactly at ordinary
            // magnifications and diverge at deep zoom, where the old pair
            // did its arithmetic at the magnitude of the device coordinate
            // instead of the magnitude of the answer -- see that function
            // for the measured table (a requested 800x600 viewport came
            // back as 800x512 at a scale of 2.15 M).
            let Some(g) = region_base_geometry(page, scale, r) else {
                return Err(RenderError::BadRasterSize {
                    width: 0,
                    height: 0,
                });
            };
            (g.width, g.height, g.ctm, g.ctm64)
        }
    };
    Ok((width, height, base_ctm, base_ctm64))
}
