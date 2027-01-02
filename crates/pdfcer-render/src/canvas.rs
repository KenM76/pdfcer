//! `Canvas` — the one thing the content-stream interpreter draws onto.
//!
//! # Why this module exists
//!
//! Interpretation, not painting, dominates a render (~83 % of a CAD
//! sheet, `docs/render-region-measurements.md` §4a), so a walk must
//! produce something replayable, not only pixels.
//!
//! `Canvas` is the seam that makes the walk's output *substitutable*. The
//! interpreter no longer knows whether the thing it draws onto is a
//! pixmap or a tape recorder; it hands over finished paths, decomposed
//! brushes and clip references, and something downstream decides whether
//! those become pixels now or a [`crate::display_list::DisplayList`] to
//! replay later.
//!
//! # The contract this type must honour, and why it is stated so bluntly
//!
//! **In paint mode, `Canvas` must be byte-for-byte indistinguishable from
//! painting into the `Pixmap` directly.** Not "visually identical", not
//! "within a rounding step" — identical, because this crate's whole test
//! suite asserts exact pixels and the pdfium parity harness compares
//! whole-page rasters. Every method here is therefore a *forward*, and the
//! brush decomposition in [`BrushSpec::to_paint`] rebuilds exactly the
//! `tiny_skia::Paint` the call site used to build inline.
//!
//! # What lives here and what deliberately does not
//!
//! Here: the target abstraction ([`Canvas`]), the owned description of a
//! paint ([`Brush`], [`BrushSpec`]), and the layer primitive
//! ([`Canvas::layer`]) that models "composite this sub-drawing as one
//! object" — which is both §11.4.5's transparency-group composite and an
//! annotation's `/CA` constant-alpha composite, because those two are the
//! same operation and always were.
//!
//! Not here: anything that knows what a PDF is. `Canvas` has no opinion
//! about operators, resources or the standard; it is a drawing target.

use crate::device_clip::FitPaint;
use std::sync::Arc;

use tiny_skia::{
    BlendMode, FillRule, FilterQuality, Mask, Paint, Path, Pattern, Pixmap, PixmapPaint,
    PremultipliedColorU8, SpreadMode, Stroke, Transform,
};

use crate::display_list::{
    ClipDef, ClipId, DeviceBounds, Op, PoisonReason, Recorder, fill_bounds, stroke_bounds,
};

use crate::cmyk_paint::{device_region, paint_solid_into_cmyk};

mod brush;
mod composite;
mod group;
mod group_pool;
mod group_space;
mod image;
mod knockout;
mod knockout_planes;
mod knockout_runs;
mod knockout_shape;
mod mask_record;
pub use brush::{Brush, BrushSpec, LayerPaint, SpotInk};
pub(crate) use group_space::InkSetup;
pub(crate) use knockout::KnockoutTarget;
pub(crate) use knockout_planes::release_spare as release_knockout_planes;

/// The clip in force at a paint, in **both** the representations the two
/// canvas modes need.
///
/// # Why one type rather than two arguments
///
/// Because the two are the same fact and must not be able to disagree.
/// Painting needs a device-sized coverage `Mask`; recording needs an index
/// into a clip table, because a mask is valid only for the pixmap geometry
/// that built it (`crate::display_list` module docs §2.2). Threading them
/// separately would let a call site pass one and forget the other, and the
/// failure mode of forgetting the id is a recorded paint that **ignores its
/// clip** — content spilling outside a clipped region, on replay only, on
/// documents nobody thought to check.
///
/// Both are read out of the graphics state together
/// ([`crate::gstate::GraphicsState::clip_ref`]), so `q`/`Q` carry them as
/// the pair they are.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ClipRef<'a> {
    /// The graphics state's own coverage mask. While recording it is the
    /// soft-mask coverage only (a recording canvas never builds a path
    /// clip). Borrowed as the `Arc` so the recorder can hold the SAME
    /// allocation rather than a copy — see `DisplayList::push_masked`.
    pub mask: Option<&'a Arc<Mask>>,
    /// The recorded clip definition — always `None` while painting.
    pub id: Option<ClipId>,
    /// Device bounds of `mask`'s non-zero region, when known
    /// (`GraphicsState::clip_bbox`); paints rasterise only those rows.
    pub bbox: Option<(f32, f32, f32, f32)>,
}

impl<'a> ClipRef<'a> {
    /// The coverage mask as the painters take it.
    pub(crate) fn coverage(self) -> Option<&'a Mask> {
        self.mask.map(|m| &**m)
    }
}

/// The interpreter's drawing target.
///
/// The interpreter cannot tell these apart, and that is the whole design:
/// one content-stream walk serves both rasterising now and recording for
/// later, so there is no second interpreter to drift.
pub(crate) enum Canvas<'a> {
    /// Draw straight into a pixmap — the original behaviour, byte for byte.
    Paint(&'a mut Pixmap),
    /// Draw nowhere; record what *would* have been drawn, for replay
    /// against a viewport chosen later (`crate::display_list`).
    Record(&'a mut Recorder),
    /// Draw into a **knockout group** (§11.4.6): every element composites
    /// against the group's *initial* backdrop rather than against the
    /// elements beneath it, so each one has to be rasterised on its own
    /// before it can be accumulated. See [`KnockoutTarget`].
    Knockout(&'a mut KnockoutTarget),
    /// Draw into a **subtractive colorant buffer** (§11.7.2, §11.6.6):
    /// the page's blending colour space is `DeviceCMYK`, so every blend
    /// and every composite on this page is required to happen in ink
    /// rather than on screen. See [`crate::cmyk_buffer::CmykBuffer`].
    ///
    /// Structurally this is the same move [`Self::Knockout`] makes and for
    /// the same reason: `tiny_skia` can rasterise a shape but cannot
    /// composite it under a model it does not implement, so the paint is
    /// rasterised to a coverage mask and composited here.
    Cmyk(&'a mut crate::cmyk_buffer::CmykBuffer),
}

impl<'a> Canvas<'a> {
    /// Wrap a pixmap as a paint-mode canvas.
    pub(crate) fn paint(pixmap: &'a mut Pixmap) -> Self {
        Self::Paint(pixmap)
    }

    /// Wrap a recorder as a recording canvas.
    pub(crate) fn record(recorder: &'a mut Recorder) -> Self {
        Self::Record(recorder)
    }

    /// Wrap a subtractive colorant buffer as a paint-mode canvas.
    ///
    /// Engaged by [`crate::render_page`] only when the page group declares
    /// a subtractive blending colour space; every other page keeps the
    /// sRGB path byte for byte.
    pub(crate) fn cmyk(buffer: &'a mut crate::cmyk_buffer::CmykBuffer) -> Self {
        Self::Cmyk(buffer)
    }

    /// The colorant buffer behind this canvas, when there is one.
    ///
    /// The counterpart to [`Canvas::pixmap_mut`] for the four operators
    /// that read their destination back — a shading, an overprint
    /// composite, a per-paint non-separable blend, a shading pattern. Each
    /// asks this first and takes its native subtractive path when the
    /// answer is `Some`; `pixmap_mut` remains the sRGB answer.
    pub(crate) fn cmyk_mut(&mut self) -> Option<&mut crate::cmyk_buffer::CmykBuffer> {
        match self {
            Self::Cmyk(b) => Some(b),
            _ => None,
        }
    }

    /// How many spot colorant planes this canvas's buffer holds, or `0` for
    /// a canvas that has no colorant buffer at all.
    ///
    /// A **read-only** peek, deliberately: its one caller
    /// (`Interpreter::overprint_would_change`) is a predicate taking
    /// `&self`, and giving it a `&mut` handle to satisfy a question about
    /// a count would let a predicate paint.
    pub(crate) fn spot_plane_count(&self) -> usize {
        match self {
            Self::Cmyk(b) => b.spot_plane_count(),
            _ => 0,
        }
    }

    /// Refuse the recording, by name, keeping the first reason.
    ///
    /// A no-op in paint mode: a painter has nothing to refuse. Callers can
    /// therefore call it **unconditionally** at a site that cannot be
    /// recorded, and that is what keeps the refusal impossible to forget —
    /// the alternative shape, `if recording { poison }`, is a branch
    /// somebody eventually writes without the poison in it.
    pub(crate) fn refuse(&mut self, reason: PoisonReason) {
        if let Self::Record(r) = self {
            r.poison(reason);
        }
    }

    /// Whether this canvas is the EXPORT recorder (`Pass 248.3`) — the one
    /// destination that can take a native gradient instead of pixels.
    pub(crate) fn exporting(&self) -> bool {
        matches!(self, Self::Record(r) if r.export.is_some())
    }

    /// Whether this canvas is the CACHE recorder, which keeps a shading as
    /// an op for replay to evaluate.
    pub(crate) fn caching(&self) -> bool {
        matches!(self, Self::Record(r) if r.export.is_none())
    }

    /// Record a shading; a no-op on every canvas but a recorder.
    pub(crate) fn push_shading(&mut self, op: crate::display_list::ShadingOp) {
        if let Self::Record(r) = self {
            r.push(Op::Shading(Arc::new(op)));
        }
    }

    /// Whether shown strings are wrapped as text for an export (G033).
    pub(crate) fn keeps_text(&self) -> bool {
        matches!(self, Self::Record(r) if r.keeps_text())
    }

    /// The registered Unicode mapping for `font` — see
    /// [`crate::display_list::RecorderState::text_font_unicode`].
    pub(crate) fn text_font_unicode(
        &self,
        font: &Arc<crate::text::LoadedFont>,
    ) -> Option<Option<Arc<pdfcer_text::text_extract::ExtractFont>>> {
        match self {
            Self::Record(r) => r.text_font_unicode(font),
            _ => None,
        }
    }

    /// Register `font`'s Unicode mapping for text capture.
    pub(crate) fn register_text_font(
        &mut self,
        font: &Arc<crate::text::LoadedFont>,
        unicode: Option<Arc<pdfcer_text::text_extract::ExtractFont>>,
    ) {
        if let Self::Record(r) = self {
            r.register_text_font(font, unicode);
        }
    }

    /// Open a text-run frame; no-op unless [`Self::keeps_text`].
    pub(crate) fn begin_text_run(&mut self) {
        if let Self::Record(r) = self
            && r.keeps_text()
        {
            r.begin_text();
        }
    }

    /// Close the frame [`Self::begin_text_run`] opened.
    pub(crate) fn end_text_run(&mut self, run: crate::display_list::TextRunInfo) {
        if let Self::Record(r) = self
            && r.keeps_text()
        {
            r.end_text(run);
        }
    }

    /// Record a shading as a native gradient fill (`Pass 248.3`).
    ///
    /// Export recorder only: returns `false` on every other canvas, and
    /// the site then takes its ordinary route. `path` is in the space
    /// `ctm` maps to device; `spec.transform` maps gradient space to that
    /// same path space.
    pub(crate) fn record_gradient(
        &mut self,
        path: &Path,
        spec: crate::shading::GradientSpec,
        rule: FillRule,
        ctm: Transform,
        clip: ClipRef<'_>,
    ) -> bool {
        let Self::Record(r) = self else {
            return false;
        };
        let Some(export) = r.export.as_mut() else {
            return false;
        };
        export.tally.shadings_as_gradients += 1;
        let brush = BrushSpec {
            brush: Brush::Gradient(Arc::new(spec)),
            blend: BlendMode::SourceOver,
            anti_alias: true,
            cmyk: None,
            spots: Vec::new(),
            process_tints: None,
            all_colorants: None,
            overprint_process: None,
        };
        r.push_masked(
            Op::Fill {
                bounds: fill_bounds(path, ctm),
                path: Arc::new(path.clone()),
                brush,
                rule,
                ctm,
                clip: clip.id,
                glyph: None,
            },
            clip.mask,
        );
        true
    }

    /// The EXPORT recorder's scratch, for a site that has just refused
    /// (`Pass 248.1`): paint the operator into it exactly as into a page,
    /// and the recorder harvests the result as an image fill under
    /// `clip`. `None` on every other canvas, including a cache-mode
    /// recorder, so a site can call it unconditionally right after
    /// `refuse` and fall through to its old behaviour on `None`.
    pub(crate) fn export_scratch(&mut self, clip: Option<ClipId>) -> Option<&mut Pixmap> {
        match self {
            Self::Record(r) => r.export_scratch(clip),
            _ => None,
        }
    }

    /// [`Self::export_scratch`] for a shading, remembered with the raster
    /// it paints (`ExportRecording::shadings`).
    pub(crate) fn export_shading_scratch(
        &mut self,
        clip: Option<ClipId>,
        source: Option<crate::gouraud::ShadingSource>,
    ) -> Option<&mut Pixmap> {
        match self {
            Self::Record(r) => r.export_scratch_for(clip, source),
            _ => None,
        }
    }

    /// Record a clipping path, when recording.
    ///
    /// Returns the new clip id, or `None` in paint mode — where the caller
    /// builds a real mask instead.
    pub(crate) fn record_clip(&mut self, def: ClipDef) -> Option<ClipId> {
        match self {
            Self::Paint(_) | Self::Knockout(_) | Self::Cmyk(_) => None,
            Self::Record(r) => Some(r.push_clip(def)),
        }
    }

    /// Device width in pixels.
    ///
    /// Load-bearing beyond the obvious: clip masks, soft masks and
    /// overprint coverage buffers are all allocated at exactly this size,
    /// so a canvas that lied about it would produce masks that do not
    /// align with the paints they gate.
    pub(crate) fn width(&self) -> u32 {
        match self {
            Self::Paint(p) => p.width(),
            Self::Record(r) => r.width,
            Self::Knockout(k) => k.accum.width(),
            Self::Cmyk(b) => b.width(),
        }
    }

    /// Device height in pixels. See [`Canvas::width`].
    pub(crate) fn height(&self) -> u32 {
        match self {
            Self::Paint(p) => p.height(),
            Self::Record(r) => r.height,
            Self::Knockout(k) => k.accum.height(),
            Self::Cmyk(b) => b.height(),
        }
    }

    /// Fill `path` (given in the space `ctm` maps to device space).
    pub(crate) fn fill(
        &mut self,
        path: &Path,
        brush: &BrushSpec,
        rule: FillRule,
        ctm: Transform,
        clip: ClipRef<'_>,
    ) {
        match self {
            Self::Paint(p) => {
                let clip = (clip.coverage(), clip.bbox);
                crate::clip_band::fill(p, path, &brush.to_paint(), rule, ctm, clip);
            }
            Self::Knockout(k) => {
                let bounds = fill_bounds(path, ctm);
                let (opaque, q_s) = brush.split_shape_and_opacity();
                k.element(bounds, q_s, brush.blend, |scratch| {
                    scratch.fill_path_fit(path, &opaque.to_paint(), rule, ctm, clip.coverage());
                });
            }
            Self::Cmyk(b) => {
                paint_solid_into_cmyk(b, path, brush, Some(rule), None, ctm, clip);
            }
            Self::Record(r) => r.push_masked(
                Op::Fill {
                    bounds: fill_bounds(path, ctm),
                    path: Arc::new(path.clone()),
                    brush: brush.clone(),
                    rule,
                    ctm,
                    clip: clip.id,
                    glyph: None,
                },
                clip.mask,
            ),
        }
    }

    /// [`Self::fill`] of a glyph outline (nonzero), recording `stamp` with
    /// it when this is a cache recorder.
    pub(crate) fn fill_glyph(
        &mut self,
        (path, ctm): (&Path, Transform),
        brush: &BrushSpec,
        clip: ClipRef<'_>,
        stamp: Option<Arc<crate::glyph_mask::GlyphStamp>>,
    ) {
        let Self::Record(r) = self else {
            return self.fill(path, brush, FillRule::Winding, ctm, clip);
        };
        let glyph = stamp.filter(|_| r.export.is_none());
        let op = Op::Fill {
            bounds: fill_bounds(path, ctm),
            path: Arc::new(path.clone()),
            brush: brush.clone(),
            rule: FillRule::Winding,
            ctm,
            clip: clip.id,
            glyph,
        };
        r.push_masked(op, clip.mask);
    }

    /// Stroke `path` with `stroke`, in the space `ctm` maps to device
    /// space.
    pub(crate) fn stroke(
        &mut self,
        path: &Path,
        brush: &BrushSpec,
        stroke: &Stroke,
        ctm: Transform,
        clip: ClipRef<'_>,
    ) {
        match self {
            Self::Paint(p) => {
                let clip = (clip.coverage(), clip.bbox);
                crate::clip_band::stroke(p, path, &brush.to_paint(), stroke, ctm, clip);
            }
            Self::Knockout(k) => {
                let bounds = stroke_bounds(path, stroke, ctm);
                let (opaque, q_s) = brush.split_shape_and_opacity();
                k.element(bounds, q_s, brush.blend, |scratch| {
                    scratch.stroke_path_fit(path, &opaque.to_paint(), stroke, ctm, clip.coverage());
                });
            }
            Self::Cmyk(b) => {
                paint_solid_into_cmyk(b, path, brush, None, Some(stroke), ctm, clip);
            }
            Self::Record(r) => r.push_masked(
                Op::Stroke {
                    bounds: stroke_bounds(path, stroke, ctm),
                    path: Arc::new(path.clone()),
                    brush: brush.clone(),
                    // One `Arc<Stroke>` per op rather than an interned table.
                    // A CAD sheet sets a line width once and strokes ten
                    // thousand segments with it, so interning is the obvious
                    // win — and is deliberately NOT taken here, because a key
                    // over a float-bearing struct with a dash `Vec` is a
                    // correctness question, and this Pass's budget is spent on
                    // byte-identity. Named as a follow-on rather than left as a
                    // silent inefficiency.
                    stroke: Arc::new(stroke.clone()),
                    ctm,
                    clip: clip.id,
                },
                clip.mask,
            ),
        }
    }

    /// The raw destination buffer, for the operations that **read pixels
    /// back** and therefore cannot be expressed as a recorded draw.
    ///
    /// Exactly two callers: `paint_overprint` (§11.7.4.3 composites
    /// against the destination's own colorants) and the soft-mask path.
    /// Both are destination-dependent by definition — there is no "record
    /// this and replay it later" formulation of *"read what is already
    /// there"*, because what is already there depends on the viewport.
    ///
    /// A recording canvas returns `None` here, and the caller's documented
    /// job is then to **poison the recording by name** rather than to
    /// quietly skip the effect. Returning `None` and letting a caller
    /// treat it as "nothing to do" would be precisely the silent
    /// wrongness rule 4 forbids.
    pub(crate) fn pixmap_mut(&mut self) -> Option<&mut Pixmap> {
        match self {
            Self::Paint(p) => Some(p),
            Self::Record(_) => None,
            // A DISCLOSED SHORTFALL, not an oversight. The three callers
            // here read the destination back — a shading, an overprint
            // composite, a non-separable per-paint blend — and there is no
            // formulation of "read what is already there" that also yields
            // the element's own shape in isolation. Handing over the
            // accumulator lets those operators run and paint the right
            // marks; what they lose is the knockout semantics for that one
            // element, which then layers instead of knocking out.
            //
            // Counted by the caller as `knockout_approximated`, and wrong
            // in a bounded, nameable way: it is the answer a NON-knockout
            // group would have given, which is also the answer every
            // element gives when its opacity is 1 (§11.4.6 — the two
            // recurrences coincide at `q_s = 1`).
            Self::Knockout(k) => {
                k.approximated += 1;
                k.touch(k.whole());
                Some(&mut k.accum)
            }
            // A colorant buffer has no sRGB pixmap to hand out, and
            // fabricating one would defeat the entire point of the buffer.
            // Every caller of this method also calls
            // [`Canvas::cmyk_mut`] first and takes a native subtractive
            // path, so reaching here with a `Cmyk` canvas means a NEW
            // destination-reading operator was added without one -- which
            // the caller reports as a refusal rather than painting wrongly.
            Self::Cmyk(_) => None,
        }
    }
}

/// Multiply a rendered group's alpha by a soft mask — §11.4.5.
///
/// # Why this multiplies ALPHA and not shape
///
/// §11.6.4.1 splits a soft mask into `f_m` (mask shape) and `q_m` (mask
/// opacity) according to `/AIS`. Under the **default** `/AIS false` the
/// mask value is the *opacity*: `f_m = 1`, `q_m = M`. So it scales `α_s`
/// and leaves `f_s` alone.
///
/// That distinction is invisible outside a knockout group — where only
/// `α_s` is read — and load-bearing inside one, because §11.4.8's
/// destination scale is `(1 − f_si)`. A renderer that routes the mask
/// through a coverage channel is silently implementing `/AIS true` for
/// every group. pdfcer's approximation here is the reverse and the safer
/// one: the mask is applied to alpha only, so a group inside a knockout
/// group knocks out by its **unmasked** shape. Named rather than hidden;
/// `/AIS true` is not yet distinguished.
///
/// The buffer is premultiplied, so both the colour and the alpha scale by
/// the same factor and the un-premultiplied colour is unchanged — which is
/// what "the mask changes how much of the group you see, not what colour
/// it is" means arithmetically.
pub fn apply_mask(buf: &mut Pixmap, mask: &Mask) {
    let data = mask.data();
    for (px, &m8) in crate::exact_over::pixels_mut(buf).iter_mut().zip(data) {
        *px = mask_px(*px, m8);
    }
}

/// [`apply_mask`] for one stored pixel.
pub(crate) fn mask_px(px: [u8; 4], m8: u8) -> [u8; 4] {
    // A fully open mask and an untouched pixel are both no-ops, and
    // together they are most of a page: a soft mask is usually a small
    // gradient on a large sheet.
    if m8 == u8::MAX || px == [0; 4] {
        return px;
    }
    #[allow(clippy::cast_possible_truncation)] // at most 255
    px.map(|v| (u32::from(v) * u32::from(m8) / 255) as u8)
}

/// [`apply_mask`] for one pixel.
fn mask_pixel(px: PremultipliedColorU8, m8: u8) -> PremultipliedColorU8 {
    let [r, g, b, a] = mask_px([px.red(), px.green(), px.blue(), px.alpha()], m8);
    PremultipliedColorU8::from_rgba(r, g, b, a).unwrap_or(px)
}

/// Composite a rendered sRGB layer or group **result** into a colorant
/// buffer — the bridge every nested drawing on a subtractive page crosses.
///
/// # What this is, honestly
///
/// The group's **interior** was composited in sRGB, by an ordinary
/// [`Canvas::Paint`] child, because a colorant buffer cannot be handed to
/// `tiny_skia` and a group's contents are rasterised the same way any other
/// content is. Its **result** then crosses into ink here, and composites
/// under §11.4.4's formula in the subtractive space, through
/// [`crate::cmyk_buffer::CmykBuffer::composite_srgb`].
///
/// So a page with groups on it gets:
///
/// | | blends in |
/// |---|---|
/// | elements painted directly on the page | **ink** — correct |
/// | a group's result against the page | **ink** — correct |
/// | elements *inside* a group, against each other | screen — **wrong** |
///
/// The third row is `Pass 97.1f`'s work and is counted here
/// ([`crate::cmyk_buffer::CmykBuffer::groups_bridged`]) rather than
/// described in a comment, because a shortfall nobody counts is a shortfall
/// nobody notices has grown.
///
/// # Why this is nonetheless an improvement and not a wash
///
/// Before this Pass **every** row above blended in screen colour. §11.4.5
/// makes the outer state — the group's `/ca` and its `/BM` — apply to the
/// group's *result*, which is precisely the composite this function
/// performs, so the row that moves is the one the standard singles out.
///
/// # The soft mask
///
/// Applied to the sRGB result before the bridge, by the same
/// [`apply_mask`] the additive path uses. §11.4.5's mask multiplies the
/// group's **alpha**, and alpha is space-independent — so performing it on
/// either side of the colour conversion gives the same answer, and doing it
/// on the sRGB side reuses code that is already tested.
fn bridge_layer_into_cmyk(
    buf: &mut crate::cmyk_buffer::CmykBuffer,
    group: &Pixmap,
    paint: LayerPaint,
    mask: Option<&Mask>,
) {
    buf.note_group_approximated();
    let region = (0, 0, buf.width(), buf.height());
    let blend = layer_blend(paint);
    let opacity = paint.opacity.clamp(0.0, 1.0);
    if let Some(m) = mask {
        let mut masked = group.clone();
        apply_mask(&mut masked, m);
        buf.composite_srgb(&masked, region, opacity, blend);
    } else {
        buf.composite_srgb(group, region, opacity, blend);
    }
}

/// Zero one rectangle of a pixmap.
///
/// `Pixmap::fill` clears the whole buffer, which is the wrong cost for a
/// per-element scratch, and `Pixmap` exposes no sub-rectangle clear — so
/// the rows are zeroed directly.
fn clear_region(p: &mut Pixmap, region: (u32, u32, u32, u32)) {
    let width = p.width();
    let (x0, y0, x1, y1) = region;
    let blank = tiny_skia::PremultipliedColorU8::TRANSPARENT;
    let px = p.pixels_mut();
    for y in y0..y1 {
        let row = (y * width) as usize;
        if let Some(span) = px.get_mut(row + x0 as usize..row + x1 as usize) {
            span.fill(blank);
        }
    }
}

/// What [`Canvas::group`] did, alongside whatever the content run returned.
#[derive(Debug)]
pub(crate) struct GroupOutcome<R> {
    /// The value the **first** content run returned.
    pub result: R,
    /// The group's contents were re-run over a copy of their own backdrop
    /// (§11.4.4). Counted by the caller so the cost is visible rather than
    /// inferred from a stopwatch.
    pub backdrop_rerun: bool,
    /// Elements of a **knockout** group that had to be composited with
    /// non-knockout semantics because they read the destination back — a
    /// shading, an overprint composite, a per-paint non-separable blend.
    /// Zero for every non-knockout group.
    pub knockout_approximated: usize,
}

/// Resolve a [`LayerPaint`] to the compositor's own blend type.
///
/// The two fields cannot both be set — `nonseparable` is `Some` exactly
/// when `blend` was parked at `SourceOver` — so this is a resolution, not a
/// merge. An unrecognised `tiny_skia::BlendMode` (one no PDF `/BM` name
/// produces) falls to `Normal`, which is what an unknown mode composites as
/// everywhere else in this crate.
fn layer_blend(paint: LayerPaint) -> crate::compositor::Blend {
    paint.nonseparable.map_or_else(
        || {
            crate::compositor::blend_from_tiny_skia(paint.blend)
                .unwrap_or(crate::compositor::Blend::Normal)
        },
        crate::compositor::Blend::NonSeparable,
    )
}

/// Shader-shaped assertions that the decomposition round-trips.
///
/// These exist because the whole safety argument for `Pass 75.0`'s
/// plumbing commit is *"`to_paint` rebuilds what the call site used to
/// build inline"*, and an argument that is only made in a comment is an
/// argument nobody can re-run.
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    #[test]
    fn solid_brush_quantises_exactly_as_the_old_inline_paint_did() {
        let c = crate::gstate::Rgb {
            r: 0.5,
            g: 0.25,
            b: 1.0,
        };
        let spec = BrushSpec::solid(c, 0.5, BlendMode::Multiply);

        // The old inline construction, reproduced here verbatim.
        let mut expected = Paint::default();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        expected.set_color_rgba8(
            (c.r * 255.0) as u8,
            (c.g * 255.0) as u8,
            (c.b * 255.0) as u8,
            (0.5_f32.clamp(0.0, 1.0) * 255.0).round() as u8,
        );
        expected.anti_alias = true;
        expected.blend_mode = BlendMode::Multiply;

        let got = spec.to_paint();
        assert_eq!(got.blend_mode, expected.blend_mode);
        assert_eq!(got.anti_alias, expected.anti_alias);
        match (got.shader, expected.shader) {
            (tiny_skia::Shader::SolidColor(a), tiny_skia::Shader::SolidColor(b)) => {
                assert_eq!(a, b)
            }
            _ => panic!("a solid brush must produce a SolidColor shader"),
        }
    }

    #[test]
    fn alpha_rounds_rather_than_truncates() {
        // 0.5 × 255 = 127.5. Truncation gives 127, rounding gives 128, and
        // the interpreter has always rounded. A regression here would be
        // one level of alpha on every semi-transparent object in every
        // document — visible in aggregate, invisible in review.
        let c = crate::gstate::Rgb {
            r: 0.0,
            g: 0.0,
            b: 0.0,
        };
        let spec = BrushSpec::solid(c, 0.5, BlendMode::SourceOver);
        assert_eq!(spec.solid_rgba().map(|q| q[3]), Some(128));
    }
}
