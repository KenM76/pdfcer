//! The reusable parsed handle — `Pass 75.0`.
//!
//! A [`DisplayList`] is one page's drawing, *already interpreted*, in a form
//! a shell can hold across frames and replay against any viewport it likes.
//! Its whole reason to exist is one measurement.
//!
//! # 1. The measurement that determines everything below
//!
//! On the reference A3 CAD sheet (`ncored-benchmark-cad-drawing.pdf`,
//! 148,517 paints · 24,128 clip ops — `docs/render-region-measurements.md`
//! §4a):
//!
//! | fact | number |
//! |---|---:|
//! | a **1 × 1 point** region — 2 pixels | ~667 ms |
//! | the whole page at scale 1 — 1,002,822 pixels | ~941 ms |
//! | the same run with every `fill_path`/`stroke_path` ablated | ~591 ms |
//! | ⇒ painting is | **~11 %** of the floor |
//! | ⇒ everything outside `Interpreter::paint` | **~83 %** |
//!
//! A two-pixel render costing 667 ms is not a rasteriser problem. Rendering
//! a **region** does not make a page cheaper, because a region still walks
//! the entire content stream; a shell that pans by re-rendering a viewport
//! therefore pays ~0.7 s **per frame** on this document. That is the
//! regression this module prevents.
//!
//! ## 1.1 Why the list stores FINISHED paths
//!
//! Because ~83 % of the cost is *outside* the paint call — tokenising,
//! operator dispatch, graphics state, and `PathBuilder` pushes. A path is
//! built incrementally by `m`/`l`/`c`/`re`, so its construction is spread
//! across thousands of operators and is **not** inside `paint()`; only
//! `builder.finish()` is.
//!
//! So the recording point is *where a finished path first exists as a
//! value*. A cache keyed any earlier would have to cache the operator
//! stream and rebuild the path — which is most of the cost it exists to
//! avoid.
//!
//! # 2. What is recorded, and in whose coordinate space
//!
//! Three op kinds ([`Op`]) plus a nesting one, and a separate table of clip
//! **definitions** ([`ClipDef`]).
//!
//! Everything is recorded in the **device space of the whole page at the
//! list's own scale** — `page_device_geometry(page, scale)`. Replaying a
//! region is then a `post_translate` by the region's device origin, which is
//! exactly the relationship `render_page_region` already has to
//! `render_page` (§4).
//!
//! ## 2.1 The list is keyed on SCALE as well as `(page, epoch)`, and that
//! is a deliberate narrowing of what the consumer asked for
//!
//! The requesting shell asked for `(page, epoch)`. This implementation adds
//! **scale**, and refuses by name when it does not match
//! ([`RenderError::DisplayListStale`]). The reason is not conservatism:
//!
//! - Half the interpreter's decisions are **device-dependent**, made from
//!   the CTM at the moment the operator runs: whether a stroke is a
//!   hairline, whether an image is minified and therefore which filter it
//!   gets, whether an image edge is anti-aliased, and the size of every
//!   clip mask. Recording at one scale and replaying at another would have
//!   to *re-derive* all of those, and each re-derivation is a second
//!   implementation of a rule that already exists — the trap this project
//!   has now written down three times.
//! - Even setting those aside, replaying at a different scale composes the
//!   transform in a different **order** (`M ∘ (B ∘ S)` versus
//!   `(M ∘ B) ∘ S`), and floating-point composition is not associative. The
//!   difference is sub-ULP in the coefficients and invisible in isolation,
//!   but the acceptance criterion for this Pass is **byte-identity**, not
//!   near-identity, and a criterion that is "usually" met is not met.
//!
//! What the narrowing costs and what it does not: **panning at a fixed
//! zoom — the per-frame case, and the one the consumer described — is
//! fully served.** A zoom *step* costs one rebuild. A shell wanting
//! continuous zoom scales its existing texture during the gesture and
//! rebuilds when it settles, which is what every viewer does and is the
//! shell's call, not this crate's.
//!
//! ## 2.2 Clips are recorded as PATHS, never as masks
//!
//! `GraphicsState::clip` is an `Option<Arc<tiny_skia::Mask>>`, and a `Mask`
//! is **device-sized**. A recorded mask would be valid only for the pixmap
//! geometry that built it, so panning would invalidate it — the precise
//! thing a display list exists to survive.
//!
//! So [`ClipDef`] stores the path, rule, CTM and parent, and masks are
//! rebuilt at replay against the region's own geometry. That is affordable
//! because the clip cache already serves **99.83 %** of applications on the
//! reference sheet: a replay pays ~41 mask builds, not 24,128.
//!
//! Recording therefore does **not** build masks at all, which is why a
//! recording pass is *cheaper* than a render rather than an extra cost on
//! top of one.
//!
//! # 3. Where the recorder REFUSES, and why refusing is the feature
//!
//! Some operators cannot be recorded faithfully, and every one of them has
//! the same shape: **it reads the destination back**.
//!
//! | operator | why it cannot be recorded |
//! |---|---|
//! | `sh` and shading patterns | evaluated per destination pixel |
//! | overprint composites (§11.7.4.3) | composites against the destination's own colorants |
//! | soft masks (`/SMask`) | built from a rendered buffer |
//!
//! A recording that hit one of these is **poisoned by name**
//! ([`PoisonReason`]) and [`record_page`] returns
//! [`RenderError::PageNotRecordable`], so the caller falls back to
//! [`crate::render_page_region`]. It does **not** return a list that
//! renders the page *nearly* right.
//!
//! That is the whole judgement, and it is worth stating plainly: **a
//! display list that is subtly wrong is strictly worse than no display
//! list**, because the wrongness is invisible at the call site and shows up
//! as a document that looks different when you pan. Refusing is loud,
//! cheap, and correct.
//!
//! The reference CAD sheet needs none of them — measured on the benchmark
//! page: `images=0 shadings=0 patterns_unpainted=0 blend_modes_applied=0
//! soft_masks_applied=0 groups_composited=0`. It is pure paths and text.
//!
//! # 4. What a replay reproduces, exactly
//!
//! [`DisplayList::replay_region`] performs, in order, precisely what
//! `render_impl` performs for a region:
//!
//! 1. the same region → device-rect arithmetic (shared code, not a copy —
//!    [`crate::region_device_geometry`]);
//! 2. a **transparent** pixmap (§11.4.7's isolated page group);
//! 3. the recorded ops, each culled against the region's device rect;
//! 4. §11.4.7's composite of the page group over nominally-white paper.
//!
//! Annotations are recorded into the list along with page content, in their
//! natural z-order, so a replay needs no document, no page and no options —
//! which is what makes a stale replay *unrepresentable* rather than merely
//! detectable. There is nothing left for a caller to pass that could
//! disagree with what was recorded.

use crate::device_clip::{FitMask, FitPaint};
use std::collections::HashMap;
use std::sync::Arc;

use pdfcer_core::object::ObjId;
use pdfcer_core::page_tree::{Page, Rect as PageRect};
use pdfcer_model::view::DocumentView;
use tiny_skia::{FillRule, Mask, Path, Pixmap, Stroke, Transform};

use crate::canvas::{Brush, BrushSpec, Canvas, LayerPaint};
use crate::font::RenderOptions;
use crate::interpret::Diagnostics;
use crate::{RenderError, RenderedPage};
use pdfcer_core::image_codec::peak::DecodeLimits;

pub(crate) mod shading_op;
pub use shading_op::{ShadingArea, ShadingOp};

/// The most memory one [`DisplayList`] may hold before recording is
/// refused: a quarter of the shell's [`DecodeLimits::memory_budget`]
/// (decision 227). `ARCHITECTURE.md` §10's output-size ceiling, applied to
/// the one output in this crate that is retained across frames.
///
/// A render is transient; a recorder retains every path, clip and image it
/// meets, so a 100 KB file could otherwise grow an unbounded allocation.
/// Counted against it: op storage, the clip table and each distinct image's
/// texels once ([`DisplayList::memory_bytes`]).
///
/// # Why a quarter
///
/// Each texel buffer the list holds was admitted by a decode checked
/// against the whole budget, and a shell keeps the list while it decodes
/// the next page, so one list may not claim the budget. A quarter puts the
/// 32-bit fallback budget (1 GiB, `wasm32`) at 256 MiB, the ceiling the
/// measurement below was taken against, and lets a 16 GiB machine's 2 GiB
/// share hold a D-size 600 dpi scan's ~1.1 GB of RGBA texels.
///
/// A false refusal costs a fallback to [`crate::render_page_region`], which
/// is correct and merely slower; a ceiling set too high costs the process.
/// A caller that hits it gets [`RenderError::PageNotRecordable`] with
/// [`PoisonReason::TooLarge`], and should render that page directly.
///
/// # Measured (texels counted)
///
/// `examples/guard_probe.rs` at the 256 MiB share, first page of 3,341
/// files (veraPDF, pdf20examples, every synthetic fixture): **0** refused
/// as too large. The largest list was 48.4 MiB (`veraPDF … 6.1.12 …
/// t03-fail-c.pdf`), 5.3x headroom. Op storage alone had measured 41.9 MiB
/// on the same file. Not swept: the working-document set (the A3 CAD
/// sheet, 29.5 MiB op-only) and the 1109-file real-world corpus, neither
/// on this machine. Firing is demonstrated only synthetically.
#[must_use]
pub fn display_list_budget(limits: &DecodeLimits) -> usize {
    usize::try_from(limits.memory_budget / 4).unwrap_or(usize::MAX)
}

/// Index of a [`ClipDef`] in a [`DisplayList`]'s clip table.
///
/// A newtype rather than a bare `u32` so a clip index cannot be confused
/// with an op index or a page number, and `Copy` because it is threaded
/// through the graphics state, which `q`/`Q` copy wholesale.
///
/// **Invariant, relied on by the replay builder:** a definition's parent
/// always has a strictly smaller index, because a clip can only be created
/// by intersecting the one already in force, which was pushed earlier. That
/// makes the table a topologically sorted DAG and makes cycle-checking
/// unnecessary rather than merely omitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClipId(u32);

impl ClipId {
    /// This id as a table index.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// One clipping path, as the definition that *produces* a mask rather than
/// as the mask itself (module docs §2.2).
#[derive(Debug, Clone)]
#[doc(hidden)]
pub struct ClipDef {
    /// The clipping path, in the space `ctm` maps to page-device space.
    ///
    /// **`None` is §8.5.4's degenerate case** — a pending clip over an
    /// *empty path*, which admits nothing. Modelled as the absence of a
    /// path rather than as a flag beside an ignored one, because the two
    /// behave differently at replay (an empty clip is an all-zero mask and
    /// does **not** multiply by its parent), and a flag that says "ignore
    /// the field next to me" is a representable invalid state waiting for
    /// someone to read the field anyway.
    pub path: Option<Arc<Path>>,
    /// `W` (nonzero) or `W*` (even-odd).
    pub rule: FillRule,
    /// Path space → page-device space at the list's scale.
    pub ctm: Transform,
    /// The clip this one was intersected with, if any.
    pub parent: Option<ClipId>,
}

/// One recorded drawing operation.
///
/// Deliberately **not** an operator: there is no `Op::SetColour`, no
/// `Op::Concat`, no `Op::Save`. The graphics state was already resolved
/// during interpretation, and re-recording it would mean re-implementing
/// the state machine at replay — a second interpreter, which is exactly
/// what this design refuses (module docs §3).
#[derive(Debug, Clone)]
#[doc(hidden)]
pub enum Op {
    /// Fill a finished path.
    Fill {
        /// The path, in the space `ctm` maps to page-device space.
        path: Arc<Path>,
        /// Colour or image, already decomposed into owned parts.
        brush: BrushSpec,
        /// Nonzero or even-odd.
        rule: FillRule,
        /// Path space → page-device space at the list's scale.
        ctm: Transform,
        /// The clip in force, if any.
        clip: Option<ClipId>,
        /// Device-space bounds at the list's scale, for the replay cull.
        /// `None` means "bounds not computable" — a degenerate or
        /// non-finite transform — and such an op is **never culled**.
        bounds: Option<DeviceBounds>,
    },
    /// Stroke a finished path.
    Stroke {
        /// The path, in the space `ctm` maps to page-device space.
        path: Arc<Path>,
        /// Colour, already decomposed into owned parts.
        brush: BrushSpec,
        /// Width, cap, join, miter limit and dash — owned, because a
        /// `Stroke`'s dash array is a `Vec`.
        ///
        /// `Arc` because consecutive strokes overwhelmingly share one: a
        /// CAD sheet sets a line width once and strokes ten thousand
        /// segments with it, and cloning the dash `Vec` per op would cost
        /// more than the path.
        stroke: Arc<Stroke>,
        /// Path space → page-device space at the list's scale.
        ctm: Transform,
        /// The clip in force, if any.
        clip: Option<ClipId>,
        /// Device-space bounds at the list's scale, **already widened for
        /// the stroke's own extent**. See [`stroke_bounds`].
        bounds: Option<DeviceBounds>,
    },
    /// A sub-drawing composited as **one object** — §11.4.5's transparency
    /// group, and an annotation's `/CA` constant alpha, which are the same
    /// operation.
    Layer {
        /// How the finished sub-drawing composites into its parent.
        paint: LayerPaint,
        /// The sub-drawing.
        ops: Vec<Op>,
        /// A §11.6.5 soft mask over the finished sub-drawing, kept ONLY
        /// by the export recorder (`Pass 248.1`).
        ///
        /// Always `None` in cache mode, which refuses the page instead
        /// (`PoisonReason::SoftMask`): a mask is a device-sized buffer
        /// built for the recording viewport, and a replay at another
        /// scale would apply it at the wrong resolution. An export is
        /// consumed at exactly the recording scale, so there the mask is
        /// valid and is carried — as an SVG `<mask>` — rather than dropped.
        mask: Option<Arc<Mask>>,
        /// §11.4.5: composited over a clear backdrop. Replay always
        /// composites isolated; a non-isolated layer whose contents read
        /// the backdrop poisons a cache recording and is logged as a
        /// `SiteCause::NonIsolatedGroup` site in an export one.
        isolated: bool,
        /// §11.4.6: each member composites over the layer's initial
        /// backdrop. Replay ignores it; carried for writers that
        /// composite the layer themselves.
        knockout: bool,
    },
    /// The paints one shown string produced, kept together with what the
    /// string SAID, so a writer can emit text instead of outlines (G033).
    ///
    /// Recorded ONLY by an export recorder asked to keep text. `ops` is
    /// exactly what would have been recorded without the wrapper, so a
    /// writer that does not want text recurses into it and produces
    /// byte-identical output.
    Text {
        /// Font, glyph ids, Unicode and per-glyph placement.
        run: Arc<TextRunInfo>,
        /// The glyphs' outline paints.
        ops: Vec<Op>,
    },
    /// A shading evaluated per destination pixel at replay. Recorded by
    /// the cache recorder only; an export records a gradient or a raster.
    Shading(Arc<ShadingOp>),
}

/// What one shown string drew, for an export that keeps text (G033).
#[derive(Debug)]
#[doc(hidden)]
pub struct TextRunInfo {
    /// The font the glyphs came from; its program is what gets embedded.
    pub font: Arc<crate::text::LoadedFont>,
    /// The program's units per em, which [`TextGlyph::to_device`] expects
    /// glyph coordinates in.
    pub upem: f32,
    /// One entry per character code shown, in order.
    pub glyphs: Vec<TextGlyph>,
    /// Glyph space → device at the pen position after the last advance:
    /// where a following string would start. EMF's last `Dx` entry.
    pub end: Transform,
}

/// One character code of a [`TextRunInfo`].
#[derive(Debug, Clone)]
#[doc(hidden)]
pub struct TextGlyph {
    /// Glyph id in the font program.
    pub gid: u32,
    /// What the code means, per the §9.10.2 ladder; `None` when unknown.
    pub unicode: Option<String>,
    /// Glyph space (font units, y up) → page-device space.
    pub to_device: Transform,
}

/// An axis-aligned device-space rectangle, as four `f32`s.
///
/// `tiny_skia::Rect` would do, but it refuses to construct an empty or
/// non-finite rectangle, and the cull wants to *store* whatever bounds it
/// got and decide later. A plain quadruple has no opinions.
#[derive(Debug, Clone, Copy, PartialEq)]
#[doc(hidden)]
pub struct DeviceBounds {
    /// Left edge, device pixels.
    pub left: f32,
    /// Top edge, device pixels.
    pub top: f32,
    /// Right edge, device pixels.
    pub right: f32,
    /// Bottom edge, device pixels.
    pub bottom: f32,
}

impl DeviceBounds {
    /// Whether these bounds can possibly mark anything inside `region`.
    ///
    /// Conservative in exactly one direction: it must never answer `false`
    /// for something that would have painted. A one-pixel slack is added
    /// on every side because an anti-aliased edge writes into the pixel
    /// *outside* the geometric bound, and because a hairline stroke is
    /// widened by the rasteriser rather than by the path.
    pub(crate) fn intersects(self, region: Self) -> bool {
        self.left - 1.0 < region.right
            && self.right + 1.0 > region.left
            && self.top - 1.0 < region.bottom
            && self.bottom + 1.0 > region.top
    }
}

/// Why a page could not be recorded (module docs §3).
///
/// Each variant names an operator class that **reads the destination back**
/// and therefore has no recordable formulation. The reason travels with the
/// error so a caller can log *what* it fell back for, rather than only that
/// it fell back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PoisonReason {
    /// A `sh` operator, or a shading used as a fill pattern (§8.7.4), on
    /// an export recording, which rasterises it into a scratch. The cache
    /// recorder keeps a shading as an op instead.
    Shading,
    /// An overprint composite (§11.7.4.3), which reads the destination's
    /// own colorants.
    Overprint,
    /// A soft mask (`/SMask` in an `/ExtGState`, §11.6.5), whose coverage
    /// comes from a rendered buffer.
    SoftMask,
    /// A tiling pattern (§8.7.3).
    TilingPattern,
    /// One of §11.3.5.3's four non-separable blend modes, which pdfcer
    /// composites per pixel against the destination (`crate::blend_nonsep`).
    NonSeparableBlend,
    /// A **non-isolated transparency group whose contents blend against
    /// their backdrop** (§11.4.4 NOTE 2). Rendering it correctly means
    /// running the group's content stream a second time over a copy of the
    /// backdrop and then applying §11.4.4's backdrop removal — both of
    /// which read the destination, so a recording cannot reproduce it.
    ///
    /// A recorded page containing one replays as the *isolated*
    /// approximation, which is why the recording is refused by name rather
    /// than quietly kept: the difference is a plausible-looking picture,
    /// not a visible failure.
    NonIsolatedGroup,
    /// The recording **scale** puts the page's own transform past what
    /// `f32` can hold, so a recorded list could not agree with a direct
    /// render.
    ///
    /// # Why this exists, and why the threshold is not a new one
    ///
    /// A display list stores each op's CTM as a `tiny_skia::Transform`,
    /// which is `f32`, and `replay_region` shifts it by the region's
    /// device origin. Both are fine while the numbers are small. At a
    /// recording scale of 5 000 a letter page's transform already carries
    /// a translation of ~4e6, where `f32`'s spacing costs half a device
    /// pixel; at 500 000 it costs 47.
    ///
    /// `Pass 74.7` fixed exactly that arithmetic **on the direct path**,
    /// which carries the CTM in `f64`
    /// ([`crate::gstate::Mat64`]). It did not fix it here, and a
    /// recording that is half a pixel out from the render it is supposed
    /// to substitute for is the module's own stated nightmare: *"a display
    /// list that is subtly wrong is strictly worse than no display list"*.
    ///
    /// **The threshold is `Mat64::needs_precise_paths` — the SAME one
    /// the direct path uses to decide whether it needs its precise
    /// route.** That is what makes this a boundary rather than a
    /// compromise: below it both paths do identical `f32` arithmetic and
    /// agree exactly; above it the direct path switches to `f64` and this
    /// one refuses. There is no scale at which the two disagree, which is
    /// the property `R211` asks of any second rendering path.
    ///
    /// For a US-Letter page this fires above a recording scale of roughly
    /// **530** — far beyond any zoom a list is worth caching for, and the
    /// fallback is a direct render that is correct at any scale.
    ScaleBeyondF32,
    /// The recording exceeded [`display_list_budget`].
    ///
    /// Unlike the others this is not a *capability* limit — the page is
    /// perfectly recordable in principle, it is simply too big to be worth
    /// holding. The remedy is the same either way: render it directly.
    TooLarge,
    /// The page's **blending colour space is subtractive** (§11.4.7,
    /// §11.7.2), so a direct render composites it in a colorant buffer and
    /// a replay cannot.
    ///
    /// # Why this is a refusal rather than a difference to live with
    ///
    /// A display list replays into a `tiny_skia::Pixmap`. That is the whole
    /// point of the type — a recorded page is re-rasterised at a viewport
    /// chosen later — and a `Pixmap` cannot hold ink. So from `Pass 97.1e`
    /// onward a subtractive page rendered directly and the same page
    /// replayed from a recording produce **different pixels**, and the
    /// replayed one is the pre-Pass approximation.
    ///
    /// That is precisely the failure this module refuses everywhere else:
    /// not a visible breakage but *a plausible wrong picture*. The comment
    /// at the recording site has said so since `Pass 97.1d`, when the space
    /// was first threaded through; it became actionable the moment a paint
    /// render started doing something different with it.
    ColorantBuffer,
}

impl PoisonReason {
    /// A short, stable name for logs and error messages.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ColorantBuffer => "subtractive blending colour space",
            Self::Shading => "shading",
            Self::Overprint => "overprint composite",
            Self::SoftMask => "soft mask",
            Self::TilingPattern => "tiling pattern",
            Self::NonSeparableBlend => "non-separable blend mode",
            Self::NonIsolatedGroup => "non-isolated transparency group",
            Self::TooLarge => "recording exceeded its share of the memory budget",
            Self::ScaleBeyondF32 => "recording scale past f32 transform precision",
        }
    }
}

/// What a [`DisplayList`] was recorded for.
///
/// # Why the caller must restate this to replay
///
/// Because `pdfcer-render` cannot tell whether a document has been edited —
/// `epoch` is the **shell's** counter, and this crate has no way to observe
/// it changing. So the only way a stale handle can be caught is for the
/// caller to say what it believes it is holding, and for the list to
/// disagree out loud ([`RenderError::DisplayListStale`]).
///
/// That is the whole of criterion 2: *"a stale handle is impossible to use
/// silently"*. A display list that renders a document's previous state
/// while reporting success is strictly worse than no cache at all.
///
/// # Why `Eq` and `Hash` are hand-written
///
/// `scale` is an `f32`, so the derived `PartialEq` would make a key
/// containing NaN unequal to itself — a cache entry that could never be
/// found again. Comparing bit patterns instead gives a total, reflexive
/// equality, which is what a *key* needs, and is why the type also carries
/// `Hash` (so a shell can use it in a `HashMap` directly).
#[derive(Debug, Clone, Copy)]
pub struct DisplayListKey {
    /// The page object this list was recorded from.
    pub page: ObjId,
    /// The caller's document-edit counter at the moment of recording.
    ///
    /// `pdfcer-render` never interprets this — it only compares it. A shell
    /// that bumps a counter on every mutation gets correct invalidation;
    /// one that does not, does not, and this crate cannot tell the
    /// difference. Stated rather than assumed.
    pub epoch: u64,
    /// Device pixels per PDF user-space unit (module docs §2.1 — this is
    /// part of the key, and deliberately so).
    pub scale: f32,
}

impl PartialEq for DisplayListKey {
    fn eq(&self, other: &Self) -> bool {
        self.page == other.page
            && self.epoch == other.epoch
            && self.scale.to_bits() == other.scale.to_bits()
    }
}

impl Eq for DisplayListKey {}

impl std::hash::Hash for DisplayListKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.page.hash(state);
        self.epoch.hash(state);
        self.scale.to_bits().hash(state);
    }
}

/// One page's drawing, interpreted once and replayable against any region
/// at the recorded scale.
///
/// Build with [`record_page`]; use with [`DisplayList::replay_region`].
/// Hold one per `(page, epoch, scale)` the shell is showing — and read
/// [`DisplayList::memory_bytes`] before deciding how many that is.
#[derive(Debug)]
pub struct DisplayList {
    key: DisplayListKey,
    /// Page-device geometry at the list's scale: the base CTM every
    /// recorded op's own CTM already includes.
    ///
    /// Kept for its documentary value and for `page_ctm()`'s consumers even
    /// though `replay_region` no longer derives a region's geometry from it
    /// — see [`Self::page_box`] for why that derivation moved.
    #[allow(dead_code)]
    page_ctm: Transform,
    /// Full-page device size at the list's scale. Not a raster size — no
    /// pixmap of this size is ever allocated — but the size every recorded
    /// clip bbox was clamped against.
    page_size: (u32, u32),
    /// The page's `CropBox` and `/Rotate`, kept so a replay can recompute
    /// a region's device geometry from the SAME `f64` arithmetic a fresh
    /// render uses.
    ///
    /// Not redundant with [`Self::page_ctm`], and the difference is the
    /// point: that transform is `f32`, so recovering the page box from it
    /// at a scale of two million recovers it to the nearest ~128 device
    /// pixels. A recorded list outlives its `Page`, so the box has to be
    /// carried rather than re-read.
    page_box: pdfcer_core::page_tree::Rect,
    /// See [`Self::page_box`].
    page_rotate: u16,
    /// The page's `/UserUnit`, carried for the same reason as
    /// [`Self::page_box`]: replay must use the scale recording used.
    page_user_unit: f64,
    ops: Vec<Op>,
    clips: Vec<ClipDef>,
    /// The recorder's running total — see `RecorderState::approx_bytes`.
    bytes: usize,
    diagnostics: Diagnostics,
}

impl DisplayList {
    /// What this list was recorded for.
    #[must_use]
    pub const fn key(&self) -> DisplayListKey {
        self.key
    }

    /// The full-page device size at the list's scale, in pixels.
    ///
    /// **Not** a raster size — recording allocates no pixmap, so this may
    /// legitimately exceed [`crate::MAX_PIXMAP_EDGE`]; a deep zoom is
    /// exactly the case where a whole-page raster is impossible and a
    /// region is not. It is what every recorded clip bounding box was
    /// clamped against, and what a shell needs to know which regions are
    /// on the page at all.
    #[must_use]
    pub const fn page_device_size(&self) -> (u32, u32) {
        self.page_size
    }

    /// The interpretation diagnostics from the recording pass — identical
    /// to what a direct render of the same page reports, because it *is*
    /// the same interpreter run.
    #[must_use]
    pub const fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    /// How many drawing operations the list holds, layers counted as one
    /// plus their contents.
    #[must_use]
    pub fn op_count(&self) -> usize {
        fn walk(ops: &[Op]) -> usize {
            ops.iter()
                .map(|op| match op {
                    Op::Fill { .. } | Op::Stroke { .. } | Op::Shading(_) => 1,
                    Op::Layer { ops, .. } => 1 + walk(ops),
                    Op::Text { ops, .. } => walk(ops),
                })
                .sum()
        }
        walk(&self.ops)
    }

    /// How many DISTINCT clipping paths the list holds.
    ///
    /// Worth exposing beside [`Self::op_count`] because the two behave
    /// completely differently at replay: ops are culled per region, clip
    /// masks are **built** per region, and a mask is a region-sized buffer.
    /// A list whose clip count is close to its op count is one whose replay
    /// will be slow for a reason no amount of culling fixes — see
    /// `RecorderState::push_clip`, where that exact failure was measured.
    #[must_use]
    pub fn clip_count(&self) -> usize {
        self.clips.len()
    }

    /// Approximate heap footprint in bytes.
    ///
    /// # Why this is `pub` rather than a debug aid
    ///
    /// Because acceptance criterion 4 is *"a held display list for a
    /// 148,517-paint sheet has a size; it is measured and documented, not
    /// assumed small"* — and a shell holding one per open page needs that
    /// number at runtime, not from a document.
    ///
    /// # What it counts, and what it deliberately does not
    ///
    /// Counted: the op vectors' own storage, every path's points and
    /// verbs, the clip table's paths, and each distinct image's texels
    /// (`Arc<Pixmap>`) **once**, however many ops paint it. The list keeps
    /// those texels alive, so they are what evicting it frees.
    ///
    /// **Not** counted: stroke parameter blocks (`Arc<Stroke>`), which are
    /// small and shared. A texel buffer also held elsewhere (the shell's own
    /// image cache) is counted here too, so a sum over several holders
    /// overstates the resident set; measure the process for that.
    #[must_use]
    pub const fn memory_bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.bytes
    }

    /// Rasterise `region` (in PDF user space) from this list.
    ///
    /// `expected` is the key the caller believes it is holding; a mismatch
    /// is refused rather than served — see [`DisplayListKey`].
    ///
    /// # Errors
    ///
    /// - [`RenderError::DisplayListStale`] if `expected` is not this list's
    ///   key.
    /// - [`RenderError::BadRasterSize`] if the region is empty or its
    ///   raster exceeds [`crate::MAX_PIXMAP_EDGE`] — the same guard, with
    ///   the same numbers, that [`crate::render_page_region`] applies.
    pub fn replay_region(
        &self,
        expected: DisplayListKey,
        region: PageRect,
    ) -> Result<RenderedPage, RenderError> {
        self.check_key(expected)?;
        // The SAME arithmetic a fresh region render uses, called rather
        // than copied: a second implementation of the corner mapping is a
        // second place for the `/Rotate` axis swap to be got wrong, and
        // "byte-identical to a fresh region render" would then be a claim
        // about two different rectangles.
        // `region_base_geometry_of`, in `f64`, which is what a fresh
        // region render now calls. The comment above is a claim about the
        // two paths agreeing, and it stopped being true the moment the
        // direct path moved to `f64` -- so this call is what keeps it a
        // fact rather than a wish. See that function for the measured
        // table: at a scale of 2.15 M a requested 800x600 viewport came
        // back as 800x512 through the `f32` route.
        #[allow(clippy::cast_possible_truncation)] // as `crate::effective_scale`
        let scale = (f64::from(self.key.scale) * self.page_user_unit) as f32;
        let g = crate::region_base_geometry_of(self.page_box, self.page_rotate, scale, region)
            .ok_or(RenderError::BadRasterSize {
                width: 0,
                height: 0,
            })?;
        let anchor = crate::region_lattice_anchor(self.page_box, self.page_rotate, scale, &g);
        self.replay_at(g.width, g.height, g.x0, g.y0, 0, anchor)
    }

    /// Replay device rows `rows` of the whole-page raster — the raster
    /// [`Self::replay_region`] produces for the page's crop box — at full
    /// width.
    ///
    /// Bands whose edges fall on multiples of [`BAND_ROW_LATTICE`] (or the
    /// page's last row) and that partition `0..height` stitch, top to
    /// bottom, into exactly that whole-page raster, byte for byte, when
    /// [`Self::band_exact`] is `Ok` (decision 223). Otherwise a band can
    /// differ by a level or two where an image or gradient is sampled, so
    /// replay the whole page instead. A list is [`Sync`], so a host may
    /// replay bands on its own threads; the engine starts none. Addressed
    /// in rows because at a non-integer scale a page-space rectangle cannot
    /// name an exact row.
    ///
    /// # Errors
    ///
    /// - [`RenderError::DisplayListStale`] as for [`Self::replay_region`].
    /// - [`RenderError::BadRasterSize`] if `rows` is empty, ends past the
    ///   page's height, or the page has no raster at this scale.
    /// - [`RenderError::BandNotAligned`] if `rows.start`, or `rows.end`
    ///   short of the last row, is not a multiple of [`BAND_ROW_LATTICE`].
    pub fn replay_rows(
        &self,
        expected: DisplayListKey,
        rows: std::ops::Range<u32>,
    ) -> Result<RenderedPage, RenderError> {
        self.check_key(expected)?;
        #[allow(clippy::cast_possible_truncation)] // as `crate::effective_scale`
        let scale = (f64::from(self.key.scale) * self.page_user_unit) as f32;
        let g =
            crate::region_base_geometry_of(self.page_box, self.page_rotate, scale, self.page_box)
                .ok_or(RenderError::BadRasterSize {
                width: 0,
                height: 0,
            })?;
        if rows.start >= rows.end || rows.end > g.height {
            return Err(RenderError::BadRasterSize {
                width: g.width,
                height: rows.end.saturating_sub(rows.start),
            });
        }
        let off = |r: u32| !r.is_multiple_of(BAND_ROW_LATTICE) && r != g.height;
        if off(rows.start) || off(rows.end) {
            return Err(RenderError::BandNotAligned {
                start: rows.start,
                end: rows.end,
                lattice: BAND_ROW_LATTICE,
            });
        }
        self.replay_at(
            g.width,
            rows.end - rows.start,
            g.x0,
            g.y0,
            rows.start,
            (0.0, 0.0),
        )
    }

    /// `Ok` when [`Self::replay_rows`] bands of this list stitch byte for
    /// byte; otherwise the first kind of op that may not.
    ///
    /// # Errors
    ///
    /// [`BandBlocker`] naming that op. Replay the whole page instead.
    pub fn band_exact(&self) -> Result<(), BandBlocker> {
        band_blocker(&self.ops).map_or(Ok(()), Err)
    }

    /// The ops, clips and raster geometry [`Self::replay_region`] replays
    /// for `region`, for the GPU scene to draw the same raster.
    #[cfg(feature = "gpu")]
    pub(crate) fn region_frame(
        &self,
        expected: DisplayListKey,
        region: PageRect,
    ) -> Result<crate::gpu::scene::Frame<'_>, RenderError> {
        self.check_key(expected)?;
        #[allow(clippy::cast_possible_truncation)] // as `crate::effective_scale`
        let scale = (f64::from(self.key.scale) * self.page_user_unit) as f32;
        let bad = RenderError::BadRasterSize {
            width: 0,
            height: 0,
        };
        let g = crate::region_base_geometry_of(self.page_box, self.page_rotate, scale, region)
            .ok_or(bad)?;
        let anchor = crate::region_lattice_anchor(self.page_box, self.page_rotate, scale, &g);
        #[allow(clippy::cast_precision_loss)] // pixel counts
        let bounds = DeviceBounds {
            left: g.x0,
            top: g.y0,
            right: g.x0 + g.width as f32,
            bottom: g.y0 + g.height as f32,
        };
        Ok(crate::gpu::scene::Frame {
            ops: &self.ops,
            clips: &self.clips,
            width: g.width,
            height: g.height,
            x0: g.x0,
            y0: g.y0,
            anchor,
            bounds,
            cancel: None,
        })
    }

    fn check_key(&self, expected: DisplayListKey) -> Result<(), RenderError> {
        if expected == self.key {
            return Ok(());
        }
        Err(RenderError::DisplayListStale {
            expected_epoch: expected.epoch,
            recorded_epoch: self.key.epoch,
            expected_scale: expected.scale,
            recorded_scale: self.key.scale,
        })
    }

    /// Replay into a `width` x `height` raster: rows `row0..` of the raster
    /// whose top-left is page-device `(x0, y0)`, edges cut on the lattice
    /// `anchor` pixels away (`device_clip::with_lattice_anchor`).
    #[allow(clippy::too_many_arguments)] // one raster's geometry, not options
    fn replay_at(
        &self,
        width: u32,
        height: u32,
        x0: f32,
        y0: f32,
        row0: u32,
        anchor: (f64, f64),
    ) -> Result<RenderedPage, RenderError> {
        if width == 0
            || height == 0
            || width > crate::MAX_PIXMAP_EDGE
            || height > crate::MAX_PIXMAP_EDGE
        {
            return Err(RenderError::BadRasterSize { width, height });
        }
        let Some(mut pixmap) = Pixmap::new(width, height) else {
            return Err(RenderError::BadRasterSize { width, height });
        };

        // The region's own device rect, in the list's page-device space —
        // which is the space every recorded `bounds` is already in, so the
        // cull is four comparisons and no arithmetic.
        #[allow(clippy::cast_precision_loss)]
        let region_bounds = DeviceBounds {
            left: x0,
            top: y0 + row0 as f32,
            right: x0 + width as f32,
            bottom: y0 + (row0 + height) as f32,
        };

        // Edges are cut and rounded in the unbanded raster's space and
        // then moved up `row0` rows (`device_clip::ROW_LATTICE`).
        let mut masks = MaskBuilder::new(&self.clips, width, height, x0, y0);
        crate::device_clip::with_lattice_anchor(anchor, || {
            crate::device_clip::with_row_origin(row0, || {
                replay_ops(&self.ops, &mut pixmap, &mut masks, region_bounds);
            });
        });

        // §11.4.7's second formula, exactly as `render_impl` performs it.
        crate::flatten_page_group_over_white(&mut pixmap);

        Ok(RenderedPage {
            pixmap,
            diagnostics: self.diagnostics.clone(),
        })
    }
}

/// Interpret one page **once** and keep the result (module docs).
///
/// The page is walked exactly as [`crate::render_page_region`] walks it —
/// same interpreter, same annotation survey, same order — but drawing into
/// a recorder instead of a pixmap. Nothing is rasterised, so this costs
/// *less* than a render rather than a render plus a recording: no clip
/// masks are built (module docs §2.2) and no spans are filled.
///
/// `epoch` is the caller's document-edit counter; see [`DisplayListKey`].
///
/// # Errors
///
/// - [`RenderError::PageNotRecordable`] if the page uses an operator with
///   no recordable formulation (module docs §3). **Fall back to
///   [`crate::render_page_region`]** — the page renders correctly, it just
///   cannot be cached.
/// - [`RenderError::Cancelled`], [`RenderError::Content`] and
///   [`RenderError::BadRasterSize`] as for a direct render.
pub fn record_page(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    epoch: u64,
    options: &RenderOptions,
) -> Result<DisplayList, RenderError> {
    let recorded = record_impl(doc, page, scale, options, false, false, false)?;
    if let Some(reason) = recorded.poison {
        return Err(RenderError::PageNotRecordable { reason });
    }
    Ok(DisplayList {
        // Carried, not derived: see the field docs. A recorded list
        // outlives the `Page` it came from, and recovering the box from
        // the `f32` `page_ctm` at deep zoom recovers it to the nearest
        // ~128 device pixels.
        page_box: page.crop_box,
        page_rotate: page.rotate,
        page_user_unit: page.user_unit,
        key: DisplayListKey {
            page: page.id,
            epoch,
            scale,
        },
        page_ctm: recorded.page_ctm,
        page_size: recorded.page_size,
        ops: recorded.ops,
        clips: recorded.clips,
        bytes: recorded.bytes,
        diagnostics: recorded.diagnostics,
    })
}

/// One page interpreted once for a WRITER rather than a cache
/// (`Pass 248.1`) — the export recorder, which never refuses.
///
/// The op stream, the clip table, the page geometry at `scale`, the
/// render diagnostics, and the [`ExportTally`] of what had to be
/// rasterised or approximated. Consumed by `crate::svg`.
#[doc(hidden)]
pub struct ExportRecording {
    pub ops: Vec<Op>,
    pub clips: Vec<ClipDef>,
    pub page_size: (u32, u32),
    pub diagnostics: Diagnostics,
    pub tally: ExportTally,
    /// Where each counted approximation was made.
    pub sites: Vec<crate::export_sites::Site>,
    /// The page group blends in a subtractive space (§11.7.2).
    pub subtractive_page: bool,
    /// Each shading harvested as an image op, keyed by that op's texels
    /// (`Arc::ptr_eq`), with what a writer needs to draw it as geometry.
    pub shadings: Vec<(Arc<Pixmap>, crate::gouraud::ShadingSource)>,
    /// Each soft mask a layer carries, keyed by that layer's mask
    /// (`Arc::ptr_eq`), with the dictionary and group it was built from.
    pub masks: Vec<(Arc<tiny_skia::Mask>, Arc<crate::mask_source::MaskSource>)>,
}

/// Record a page in export mode (`Pass 248.1`).
///
/// # Errors
///
/// As [`record_page`] EXCEPT `PageNotRecordable`, which cannot occur:
/// export mode has no byte ceiling and rasterises rather than refuses.
/// `ScaleBeyondF32` remains a `BadRasterSize`-class refusal of the
/// requested resolution, since an export scale past `f32` precision
/// would misplace geometry by whole pixels.
#[doc(hidden)]
pub fn record_page_for_export(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    options: &RenderOptions,
    keep_text: bool,
) -> Result<ExportRecording, RenderError> {
    let recorded = record_impl(doc, page, scale, options, true, keep_text, false)?;
    Ok(recorded.into_export())
}

/// [`record_page_for_export`] with the page composited in ink whatever its
/// group says, as a separation preview renders it, so overprint is decided
/// per colorant as the plates it feeds are (`pdfcer_emf::export_emf_plates`).
#[doc(hidden)]
pub fn record_page_for_plates(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    options: &RenderOptions,
) -> Result<ExportRecording, RenderError> {
    Ok(record_impl(doc, page, scale, options, true, false, true)?.into_export())
}

impl Recorded {
    fn into_export(self) -> ExportRecording {
        let recorded = self;
        ExportRecording {
            ops: recorded.ops,
            clips: recorded.clips,
            page_size: recorded.page_size,
            diagnostics: recorded.diagnostics,
            tally: recorded.tally,
            sites: recorded.sites.sites,
            subtractive_page: recorded.sites.subtractive_page,
            shadings: recorded.shadings,
            masks: recorded.masks,
        }
    }
}

/// What one recording walk produced, before either caller shapes it.
struct Recorded {
    page_ctm: Transform,
    page_size: (u32, u32),
    ops: Vec<Op>,
    clips: Vec<ClipDef>,
    bytes: usize,
    diagnostics: Diagnostics,
    poison: Option<PoisonReason>,
    tally: ExportTally,
    sites: crate::export_sites::SiteLog,
    shadings: Vec<(Arc<Pixmap>, crate::gouraud::ShadingSource)>,
    masks: Vec<(Arc<tiny_skia::Mask>, Arc<crate::mask_source::MaskSource>)>,
}

/// `options` for a recording, which is made at the output scale and never
/// at a supersampled raster's fine one: the interpreter's device-pixel
/// thresholds (the thinnest stroke, the sub-pixel cull) scale by
/// [`crate::EdgeAntialiasing::pixel_factor`], and here one device pixel is
/// one recorded pixel. `Off` keeps `Supersampled`'s hard edges at factor 1.
fn at_recording_scale(options: &RenderOptions) -> std::borrow::Cow<'_, RenderOptions> {
    use crate::EdgeAntialiasing;
    if options.edge_antialiasing == EdgeAntialiasing::Supersampled {
        std::borrow::Cow::Owned(
            options
                .clone()
                .with_edge_antialiasing(EdgeAntialiasing::Off),
        )
    } else {
        std::borrow::Cow::Borrowed(options)
    }
}

/// The one walk both [`record_page`] and [`record_page_for_export`]
/// share — same interpreter, same annotation survey, same order — so the
/// cache and the export cannot disagree about what a page contains.
fn record_impl(
    doc: &DocumentView<'_>,
    page: &Page,
    scale: f32,
    options: &RenderOptions,
    export: bool,
    keep_text: bool,
    force_ink: bool,
) -> Result<Recorded, RenderError> {
    let options = &*at_recording_scale(options);
    let (page_w, page_h, page_ctm) = crate::page_device_geometry(page, scale);
    // Export is full resolution whatever the viewer asked (decision 227).
    let policy = if export {
        options.policy()
    } else {
        let t = page_ctm;
        let ctm = [t.sx, t.ky, t.kx, t.sy].map(f64::from);
        options.policy_for_page(page.user_unit, ctm)
    };
    // A recording allocates no raster, so the MAX_PIXMAP_EDGE ceiling does
    // NOT apply here — that is the point of recording at a deep zoom. Zero
    // still has to be refused: a page with no extent has no geometry to
    // record clip bounds against.
    if page_w == 0 || page_h == 0 {
        return Err(RenderError::BadRasterSize {
            width: page_w,
            height: page_h,
        });
    }
    // AND THE PRECISION CEILING, which is the other half of "recording at
    // a deep zoom" and was missing until `Pass 74.7` gave the direct path a
    // precision this one does not have.
    //
    // Everything in a recorded list is `f32`: each op's CTM, and the
    // `post_translate` `replay_region` applies to move it into the region's
    // space. Past the point where that arithmetic costs a twentieth of a
    // pixel, a replay and a direct render of the same page stop agreeing —
    // and this module's whole posture is that a list which is subtly wrong
    // is worse than no list.
    //
    // The test is `Mat64::needs_precise_paths`, the SAME predicate the
    // interpreter uses to decide whether it needs its `f64` path. Below it,
    // both paths do identical `f32` arithmetic and agree exactly; above it,
    // one switches to `f64` and the other refuses. No scale exists at which
    // they quietly disagree, which is what `R211` asks of a second
    // rendering path.
    if crate::gstate::Mat64::from_f32(page_ctm).needs_precise_paths() {
        return Err(RenderError::PageNotRecordable {
            reason: PoisonReason::ScaleBeyondF32,
        });
    }

    let mut recorder = if export {
        // A page-sized scratch is the export mode's whole mechanism; an
        // unallocatable one is the same refusal a render would make.
        let mut r = Recorder::new_for_export(page_w, page_h).ok_or(RenderError::BadRasterSize {
            width: page_w,
            height: page_h,
        })?;
        if let Some(e) = r.export.as_mut() {
            e.keep_text = keep_text;
        }
        r
    } else {
        let mut r = Recorder::new(page_w, page_h);
        r.max_bytes = display_list_budget(&options.decode_limits);
        r
    };
    let scope = options.effective_annotation_scope();
    // Resolved ONCE, and used for two things that must not disagree: what
    // the interpreter is told the blending space is, and whether this page
    // is recordable at all.
    // THE SAME PREDICATE THE DIRECT RENDER USES, including the same
    // `page_blend_space_source` setting -- decision 084's rule that two
    // paths which must agree share the predicate deciding when they can,
    // rather than each computing its own. A recording that judged the
    // blending space differently from the render would refuse the wrong
    // pages, and both directions are bad: refusing too few hands back a
    // replay that composites in the wrong space.
    let page_space = if scope.paints_page_content() {
        crate::interpret::page_blend_space(
            doc,
            page.id,
            &page.resources,
            &mut Default::default(),
            options.policy().page_blend_space_source,
        )
        .0
    } else {
        crate::compositor::BlendSpace::Additive
    };
    let page_space = if force_ink && scope.paints_page_content() {
        crate::compositor::BlendSpace::Subtractive
    } else {
        page_space
    };
    if page_space.is_subtractive()
        && let Some(e) = recorder.export.as_mut()
    {
        e.sites.mark_subtractive_page();
    }
    let diagnostics = {
        let mut canvas = Canvas::record(&mut recorder);
        // REFUSED BEFORE A SINGLE OPERATOR IS WALKED. A direct render of
        // a subtractive page composites it in a colorant buffer; a replay
        // cannot, because a replay's destination is a `Pixmap`. Recording
        // it anyway would hand the caller a cache entry that renders a
        // DIFFERENT and worse picture than the uncached path -- which is
        // the exact failure mode every other `PoisonReason` in this module
        // exists to prevent, and the one hardest to notice, because the
        // replayed page looks entirely reasonable.
        if page_space.is_subtractive() {
            canvas.refuse(PoisonReason::ColorantBuffer);
        }
        let mut diagnostics = if scope.paints_page_content() {
            let mut content = pdfcer_core::content::ContentChunks::from_page(doc, page)?;
            content.prime()?;
            let initial = crate::gstate::GraphicsState::default_with_ctm(page_ctm);
            let mut diagnostics = crate::interpret::run_on(
                doc,
                content,
                &page.resources,
                &options.fonts,
                initial,
                &mut canvas,
                options.cancel.as_ref(),
                policy,
                // §11.4.7's page group carries the blending colour
                // space, and a RECORDING must resolve it exactly as a
                // paint does — a display list that recorded the wrong
                // space would replay a plausible wrong picture, which
                // is the one outcome this module refuses everywhere
                // else by poisoning.
                page_space,
            );
            diagnostics.contents_streams_unresolved = page.contents_unresolved;
            diagnostics
        } else {
            Diagnostics {
                page_content_suppressed: true,
                ..Diagnostics::default()
            }
        };
        // Set on BOTH branches, unlike `contents_streams_unresolved` above:
        // the page-tree walk decides this whether or not page content is
        // painted, so a scope that suppresses content has no excuse for
        // dropping a fact it already holds.
        diagnostics.page_resources_defaulted = page.resources_defaulted;
        diagnostics.page_crop_box = page.crop_box_resolution;
        crate::annot::survey_page_annotations(
            doc,
            page,
            page_ctm,
            &options.fonts,
            scope,
            &mut diagnostics,
            &mut canvas,
            options.cancel.as_ref(),
            policy,
        );
        diagnostics
    };

    if options
        .cancel
        .as_ref()
        .is_some_and(crate::cancel::RenderCancel::is_cancelled)
    {
        return Err(RenderError::Cancelled);
    }
    // Checked AFTER the walk, deliberately: the walk is what discovers the
    // refusal, and a page whose LAST operator is a shading is exactly as
    // unrecordable as one whose first is.
    let poison = recorder.poison_reason();
    let tally = recorder.export_tally();
    // The page's last shading is still in the scratch; harvest it so its
    // pairing is taken with the rest (`finish` would harvest it too late).
    recorder.harvest();
    let shadings = recorder
        .export
        .as_mut()
        .map(|e| std::mem::take(&mut e.shadings))
        .unwrap_or_default();
    let masks = recorder
        .export
        .as_mut()
        .map(|e| std::mem::take(&mut e.masks))
        .unwrap_or_default();
    let sites = recorder
        .export
        .as_mut()
        .map(|e| {
            e.sites.finish();
            std::mem::take(&mut e.sites)
        })
        .unwrap_or_default();
    let bytes = recorder.approx_bytes;
    let (ops, clips) = recorder.finish();
    Ok(Recorded {
        page_ctm,
        page_size: (page_w, page_h),
        ops,
        clips,
        bytes,
        diagnostics,
        poison,
        tally,
        sites,
        shadings,
        masks,
    })
}

/// Rows a [`DisplayList::replay_rows`] band must start and end on.
pub const BAND_ROW_LATTICE: u32 = crate::device_clip::ROW_LATTICE;

/// Why [`DisplayList::band_exact`] refused: the first op kind whose
/// sampling is not invariant under an integer row shift, because tiny-skia
/// inverts a shader transform that includes the band's offset in `f32`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[non_exhaustive]
pub enum BandBlocker {
    /// An image, sampled through a pattern shader.
    #[error("an image is sampled through a shader")]
    Image,
    /// A gradient, from the export recorder.
    #[error("a gradient is sampled through a shader")]
    Gradient,
    /// A soft mask applied to a group's result.
    #[error("a group carries a soft mask raster")]
    LayerMask,
    /// A shading, whose inverse transform includes the band's offset.
    #[error("a shading is sampled through an inverted transform")]
    Shading,
}

fn band_blocker(ops: &[Op]) -> Option<BandBlocker> {
    use crate::canvas::Brush;
    let brush = |b: &crate::canvas::BrushSpec| match b.brush {
        Brush::Solid { .. } => None,
        Brush::Image { .. } => Some(BandBlocker::Image),
        Brush::Gradient(_) => Some(BandBlocker::Gradient),
    };
    ops.iter().find_map(|op| match op {
        Op::Fill { brush: b, .. } | Op::Stroke { brush: b, .. } => brush(b),
        Op::Text { ops, .. } => band_blocker(ops),
        Op::Shading(_) => Some(BandBlocker::Shading),
        Op::Layer { ops, mask, .. } => mask
            .as_ref()
            .map(|_| BandBlocker::LayerMask)
            .or_else(|| band_blocker(ops)),
    })
}

/// Draw `ops` into `pixmap`, culling anything that cannot mark `region`.
#[doc(hidden)]
pub fn replay_ops(
    ops: &[Op],
    pixmap: &mut Pixmap,
    masks: &mut MaskBuilder<'_>,
    region: DeviceBounds,
) {
    for op in ops {
        match op {
            Op::Fill {
                path,
                brush,
                rule,
                ctm,
                clip,
                bounds,
            } => {
                if bounds.is_some_and(|b| !b.intersects(region)) {
                    continue;
                }
                let mask = masks.mask_for(*clip);
                pixmap.fill_path_fit(
                    path,
                    &brush.to_paint(),
                    *rule,
                    masks.to_region(*ctm),
                    mask.as_deref(),
                );
            }
            Op::Stroke {
                path,
                brush,
                stroke,
                ctm,
                clip,
                bounds,
            } => {
                if bounds.is_some_and(|b| !b.intersects(region)) {
                    continue;
                }
                let mask = masks.mask_for(*clip);
                pixmap.stroke_path_fit(
                    path,
                    &brush.to_paint(),
                    stroke,
                    masks.to_region(*ctm),
                    mask.as_deref(),
                );
            }
            Op::Text { ops, .. } => replay_ops(ops, pixmap, masks, region),
            Op::Shading(op) => {
                if op.bounds().intersects(region) {
                    shading_op::replay(op, pixmap, masks);
                }
            }
            Op::Layer {
                paint, ops, mask, ..
            } => {
                // Same size as the destination and TRANSPARENT to start —
                // §11.4.7's isolated backdrop, and the same buffer
                // `Canvas::layer` allocates in paint mode.
                let Some(mut buf) = Pixmap::new(pixmap.width(), pixmap.height()) else {
                    continue;
                };
                replay_ops(ops, &mut buf, masks, region);
                // A soft mask on the group's RESULT (§11.4.5), the way
                // `Canvas::group` applies it in paint mode. Only an export
                // recording ever carries one; see `Op::Layer::mask`.
                if let Some(mask) = mask {
                    crate::canvas::apply_mask(&mut buf, mask);
                }
                pixmap.draw_pixmap(
                    0,
                    0,
                    buf.as_ref(),
                    &tiny_skia::PixmapPaint {
                        opacity: paint.opacity.clamp(0.0, 1.0),
                        blend_mode: paint.blend,
                        quality: tiny_skia::FilterQuality::Nearest,
                    },
                    Transform::identity(),
                    // No mask: the contents were already clipped while
                    // being drawn.
                    None,
                );
            }
        }
    }
}

/// Rebuilds recorded [`ClipDef`]s into region-sized masks, once each.
///
/// # Why this is memoised and why that is the affordable half of the design
///
/// A page applies far more clips than it defines — 24,128 applications over
/// ~40 distinct masks on the reference sheet, one path alone accounting for
/// 97.3 %. Rebuilding per application would make replay slower than the
/// interpretation it replaces; rebuilding per *definition* costs ~41 masks.
///
/// The memo is keyed by [`ClipId`], and because a definition's parent always
/// has a smaller index (see [`ClipId`]), recursion terminates without a
/// cycle check.
#[doc(hidden)]
pub struct MaskBuilder<'a> {
    defs: &'a [ClipDef],
    built: Vec<Option<Option<Arc<Mask>>>>,
    width: u32,
    height: u32,
    x0: f32,
    y0: f32,
}

impl<'a> MaskBuilder<'a> {
    /// A builder for masks over `defs`, at `width` x `height` device pixels
    /// whose top-left is (`x0`, `y0`).
    pub fn new(defs: &'a [ClipDef], width: u32, height: u32, x0: f32, y0: f32) -> Self {
        Self {
            defs,
            built: vec![None; defs.len()],
            width,
            height,
            x0,
            y0,
        }
    }

    /// A recorded page-device CTM, moved into this region's device space.
    ///
    /// One `post_translate` by the region's device origin — which is
    /// precisely the difference between the base CTM `render_page` uses and
    /// the one `render_page_region` uses, so this is the region relationship
    /// the crate already has, applied at a different point in the chain.
    fn to_region(&self, ctm: Transform) -> Transform {
        ctm.post_translate(-self.x0, -self.y0)
    }

    /// The region's page-device top-left.
    fn origin(&self) -> (f32, f32) {
        (self.x0, self.y0)
    }

    /// The masks' size in pixels, which is the target's.
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn mask_for(&mut self, id: Option<ClipId>) -> Option<Arc<Mask>> {
        let id = id?;
        if let Some(cached) = self.built.get(id.index())? {
            return cached.clone();
        }
        let def = self.defs.get(id.index())?.clone();
        // Parent first — except for an empty clip, which deliberately does
        // NOT recurse: it admits nothing regardless of what it was
        // intersected with, and the painting path models it as a bare
        // all-zero mask rather than as a product.
        let parent = if def.path.is_none() {
            None
        } else {
            self.mask_for(def.parent)
        };
        let built = self.build(&def, parent.as_deref());
        if let Some(slot) = self.built.get_mut(id.index()) {
            *slot = Some(built.clone());
        }
        built
    }

    fn build(&self, def: &ClipDef, parent: Option<&Mask>) -> Option<Arc<Mask>> {
        let mut mask = Mask::new(self.width, self.height)?;
        let Some(path) = def.path.as_deref() else {
            // `Mask::new` zero-fills, so an all-zero mask is already what
            // an empty clip is. Stated rather than left implicit, because
            // "the constructor zeroes" is exactly the assumption a future
            // allocator change would break silently.
            return Some(Arc::new(mask));
        };
        mask.fill_path_fit(path, def.rule, true, self.to_region(def.ctm));
        if let Some(old) = parent {
            // The painting path restricts this multiply to the new path's
            // device bounds and documents that the restriction is an
            // IDENTITY (outside them the new mask is zero, and 0 × old is
            // 0). Doing it unrestricted here therefore produces the same
            // bytes, and is one fewer place for the bounds arithmetic to
            // be wrong.
            let old_data = old.data();
            for (n, o) in mask.data_mut().iter_mut().zip(old_data.iter()) {
                *n = u8::try_from((u16::from(*n) * u16::from(*o)) / 255).unwrap_or(255);
            }
        }
        Some(Arc::new(mask))
    }
}

/// A path's approximate heap footprint.
///
/// The single definition, used by the recorder's running total and therefore
/// by [`DisplayList::memory_bytes`] — see `RecorderState::approx_bytes` for
/// why those must not be two calculations.
fn path_bytes(p: &Path) -> usize {
    std::mem::size_of::<Path>() + std::mem::size_of_val(p.points()) + p.verbs().len()
}

/// One op's approximate heap footprint, its nested layer contents included.
fn op_bytes(op: &Op) -> usize {
    std::mem::size_of::<Op>()
        + match op {
            Op::Fill { path, .. } | Op::Stroke { path, .. } => path_bytes(path),
            Op::Layer { ops, .. } | Op::Text { ops, .. } => ops.iter().map(op_bytes).sum(),
            Op::Shading(op) => op.bytes(),
        }
}

/// Device-space bounds of a filled path under `ctm`.
pub(crate) fn fill_bounds(path: &Path, ctm: Transform) -> Option<DeviceBounds> {
    let b = path.bounds().transform(ctm)?;
    Some(DeviceBounds {
        left: b.left(),
        top: b.top(),
        right: b.right(),
        bottom: b.bottom(),
    })
}

/// Device-space bounds of a **stroked** path under `ctm`.
///
/// # Why this is deliberately generous
///
/// A stroke marks outside its path's own bounds — by half the line width
/// everywhere, by more at a miter join, and by the cap at an open end. The
/// exact answer is `path.stroke(...)`'s outline, which costs about as much
/// as painting the stroke and would defeat the cull it feeds.
///
/// So the path bounds are outset in **path space** by `width/2 × miter
/// limit` (the worst case a miter can reach) before transforming, and the
/// caller's [`DeviceBounds::intersects`] adds a further device pixel.
///
/// The asymmetry is the point: over-estimating costs a paint that would
/// have been culled; under-estimating **drops a visible mark**, and the
/// acceptance criterion is byte-identity. A zero width is treated as one
/// device pixel, because that is what the rasteriser draws for a hairline.
pub(crate) fn stroke_bounds(path: &Path, stroke: &Stroke, ctm: Transform) -> Option<DeviceBounds> {
    let b = path.bounds();
    let pad = (stroke.width / 2.0) * stroke.miter_limit.max(1.0);
    let pad = if pad.is_finite() { pad.max(0.0) } else { 0.0 };
    let outset = tiny_skia::Rect::from_ltrb(
        b.left() - pad,
        b.top() - pad,
        b.right() + pad,
        b.bottom() + pad,
    )?;
    let d = outset.transform(ctm)?;
    // A hairline (width 0, or a width that scales below a pixel) is drawn
    // one device pixel wide whatever the geometry says.
    Some(DeviceBounds {
        left: d.left() - 1.0,
        top: d.top() - 1.0,
        right: d.right() + 1.0,
        bottom: d.bottom() + 1.0,
    })
}

/// The clip table and op stack a recording canvas writes into.
///
/// Lives here rather than in `canvas` because everything it stores is a
/// display-list concept; `canvas` knows only that it has somewhere to put
/// what it is handed.
pub(crate) struct RecorderState {
    /// Full-page device size at the recording scale — what
    /// `Canvas::width`/`height` report, and what clip bboxes clamp to.
    pub width: u32,
    pub height: u32,
    /// The op-vector stack. `frames[0]` is the page; a `Layer` pushes.
    pub frames: Vec<Vec<Op>>,
    /// Clip definitions, parents always at smaller indices.
    pub clips: Vec<ClipDef>,
    /// Definitions already recorded, keyed by `(build hash, parent)` — see
    /// [`RecorderState::push_clip`] for why this table is load-bearing
    /// rather than an optimisation.
    seen_clips: HashMap<(u64, Option<ClipId>), ClipId>,
    /// The first refusal, if any. First rather than last because it is the
    /// one whose context a reader can still reconstruct.
    pub poison: Option<PoisonReason>,
    /// Running heap estimate, in the same units [`DisplayList::memory_bytes`]
    /// reports.
    ///
    /// Accumulated rather than computed at the end **on purpose**: the number
    /// that guards [`display_list_budget`] and the number reported to the
    /// caller must be the *same* number, or the guard enforces something the
    /// caller cannot see. Doing it incrementally also means a runaway page is
    /// refused while it runs rather than after it has already allocated.
    pub approx_bytes: usize,
    /// The ceiling `approx_bytes` is charged against.
    ///
    /// Set from [`display_list_budget`] by `record_impl`; a field for
    /// exactly one reason: **so the refusal can be tested.** Proving the
    /// guard fires by recording 256 MiB of real ops would be a minute-long
    /// test that allocates a quarter of a gigabyte to assert one boolean;
    /// proving it with a small limit and four ops is the same assertion in
    /// milliseconds. A guard whose only evidence is that it compiles is a
    /// guard nobody has seen work.
    pub max_bytes: usize,
    /// Texels already charged, keyed by address. The `Arc` is held so an
    /// address cannot be reused by a later image while recording.
    seen_texels: HashMap<usize, Arc<Pixmap>>,
    /// `Some` in EXPORT mode (`Pass 248.1`): the recording is consumed
    /// at exactly this scale by a writer (SVG), never replayed at
    /// another, so nothing needs refusing — what cannot be recorded as
    /// geometry is rasterised into the scratch and recorded as an image
    /// fill, and what is approximated is COUNTED. See [`ExportState`].
    pub export: Option<ExportState>,
}

/// What the export recorder keeps beside the op stack (`Pass 248.1`).
///
/// # The design in one paragraph
///
/// The cache recorder refuses by name every operator that reads the
/// destination back, because a *cache* that replays a plausible wrong
/// picture is worse than none (module docs §3, `R211`). An *export* is
/// different in exactly one way: it is consumed once, at the recording
/// scale, by a writer that can embed a raster. So the same sites that call
/// `refuse` get a second answer here — a transparent page-sized scratch
/// they paint into as if it were the page, which the recorder then
/// **harvests** into an `Op::Fill` carrying the painted region as an
/// image, clipped by the clip that was in force. Every such fallback and
/// every approximation is tallied so the SVG's disclosure can say what
/// is raster inside it and what was drawn `Normal` where the file asked
/// for something the format cannot express.
///
/// # Why the scratch is harvested per operator, not per page
///
/// Because ordering is the whole point of a display list. A shading
/// painted between two fills must land between them; harvesting lazily
/// **before the next op is pushed** (and at every frame boundary) keeps
/// the z-order exact, and harvesting eagerly when a SECOND fallback
/// arrives keeps each one under its own clip.
pub(crate) struct ExportState {
    /// The page-sized transparent buffer fallback sites paint into.
    pub scratch: Pixmap,
    /// The clip in force when the scratch was last handed out; it becomes
    /// the harvested op's clip.
    pub pending_clip: Option<ClipId>,
    /// Whether the scratch has been handed out since the last harvest.
    pub dirty: bool,
    /// What was rasterised or approximated, for the disclosure.
    pub tally: ExportTally,
    /// Whether shown strings are wrapped in [`Op::Text`] (G033).
    pub keep_text: bool,
    /// Each font seen while keeping text, with its §9.10.2 Unicode
    /// mapping. The `Arc` is held so its address cannot be reused by a
    /// different font within the walk.
    pub text_fonts: Vec<(
        Arc<crate::text::LoadedFont>,
        Option<Arc<pdfcer_core::text_extract::ExtractFont>>,
    )>,
    /// Where the tallied approximations were made (`Pass 700.12`).
    pub sites: crate::export_sites::SiteLog,
    /// The shading the scratch was last handed out for, if any.
    pub pending_shading: Option<crate::gouraud::ShadingSource>,
    /// Each harvested shading raster with the shading that painted it.
    pub shadings: Vec<(Arc<Pixmap>, crate::gouraud::ShadingSource)>,
    /// Each soft mask built while recording, with what it was built from.
    pub masks: Vec<(Arc<tiny_skia::Mask>, Arc<crate::mask_source::MaskSource>)>,
}

/// The inclusive pixel box of every pixel of `scratch` with coverage, or
/// `None` when nothing was painted. A full scan of the page per harvest is
/// the price of not threading a dirty rect through every fallback painter.
fn painted_box(scratch: &Pixmap) -> Option<(u32, u32, u32, u32)> {
    let w = scratch.width();
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for (i, px) in scratch.pixels().iter().enumerate() {
        if px.alpha() == 0 {
            continue;
        }
        #[allow(clippy::cast_possible_truncation)]
        let (x, y) = ((i as u32) % w, (i as u32) / w);
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    (x0 != u32::MAX).then_some((x0, y0, x1, y1))
}

/// What an export recording could not express as geometry, counted
/// (`Pass 248.1`). Every field is a rule-4 disclosure, not decoration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExportTally {
    /// Shadings (`sh` and shading-pattern fills) embedded as RASTER at
    /// the export resolution rather than as gradients — the ones with no
    /// native SVG form (function-based, meshes, two-circle radials, a
    /// `/Background` or `/BBox`, an incomplete ramp).
    pub shadings_rasterised: u32,
    /// Shadings written as NATIVE gradients (`Pass 248.3`): axial and
    /// focal radial. A count of fidelity, not shortfall.
    pub shadings_as_gradients: u32,
    /// Transparency groups whose §11.6.5 soft mask was KEPT (as a mask
    /// image) rather than refused. A count of fidelity, not shortfall.
    pub soft_masks_kept: u32,
    /// Paints under overprint that were composited `Normal` instead —
    /// a knocked-out backdrop where a press would show overprinted ink.
    pub overprint_approximated: u32,
    /// Per-paint §11.3.5.3 non-separable blends drawn `Normal`. (A
    /// GROUP's non-separable mode is expressed as `mix-blend-mode` and is
    /// not counted here.)
    pub nonseparable_approximated: u32,
    /// Non-isolated groups recorded with isolated semantics (§11.4.4).
    pub non_isolated_groups_isolated: u32,
    /// The page declared a subtractive blending space and was
    /// composited on screen instead (§11.7.2).
    pub colorant_buffer_on_screen: u32,
    /// Tiling patterns, if any site ever refuses for one.
    pub tiling_patterns: u32,
}

impl ExportTally {
    /// Whether anything at all was rasterised or approximated.
    #[must_use]
    pub fn is_exact(&self) -> bool {
        // A native gradient is exact; it is counted, not confessed.
        let mut without = *self;
        without.shadings_as_gradients = 0;
        without == Self::default()
    }
}

impl RecorderState {
    pub(crate) fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            frames: vec![Vec::new()],
            clips: Vec::new(),
            seen_clips: HashMap::new(),
            seen_texels: HashMap::new(),
            poison: None,
            approx_bytes: 0,
            max_bytes: display_list_budget(&DecodeLimits::default()),
            export: None,
        }
    }

    /// An EXPORT recorder (`Pass 248.1`): never refuses, rasterises what
    /// it cannot record, and has no byte ceiling — the recording is
    /// written out once, not held across frames. See [`ExportState`].
    ///
    /// Returns `None` if the page-sized scratch cannot be allocated.
    pub(crate) fn new_for_export(width: u32, height: u32) -> Option<Self> {
        let scratch = Pixmap::new(width, height)?;
        let mut state = Self::new(width, height);
        state.max_bytes = usize::MAX;
        state.export = Some(ExportState {
            scratch,
            pending_clip: None,
            dirty: false,
            tally: ExportTally::default(),
            keep_text: false,
            text_fonts: Vec::new(),
            sites: crate::export_sites::SiteLog::default(),
            pending_shading: None,
            shadings: Vec::new(),
            masks: Vec::new(),
        });
        Some(state)
    }

    /// `op`'s size plus the texels of each image it paints that this
    /// recording has not charged yet.
    fn charge(&mut self, op: &Op) -> usize {
        op_bytes(op) + self.new_texel_bytes(op)
    }

    fn new_texel_bytes(&mut self, op: &Op) -> usize {
        match op {
            Op::Fill { brush, .. } | Op::Stroke { brush, .. } => match &brush.brush {
                Brush::Image { texels, .. } => {
                    let key = Arc::as_ptr(texels).addr();
                    if self.seen_texels.contains_key(&key) {
                        return 0;
                    }
                    self.seen_texels.insert(key, Arc::clone(texels));
                    texels.data().len()
                }
                _ => 0,
            },
            Op::Layer { ops, .. } | Op::Text { ops, .. } => {
                ops.iter().map(|o| self.new_texel_bytes(o)).sum()
            }
            Op::Shading(_) => 0,
        }
    }

    /// Append an op to the innermost open frame, charging its size against
    /// [`RecorderState::max_bytes`].
    ///
    /// Once the ceiling is crossed the recording is poisoned and further ops
    /// are **dropped** rather than stored: there is nothing to gain by
    /// growing a list that has already been refused. The walk itself
    /// continues rather than unwinding, so the diagnostics still describe
    /// what the page actually contains — the recording is what failed, not
    /// the interpretation.
    pub(crate) fn push(&mut self, op: Op) {
        // Export mode: anything a fallback site painted into the scratch
        // happened BEFORE this op, so it is recorded before it.
        self.harvest();
        if self.poison == Some(PoisonReason::TooLarge) {
            return;
        }
        self.approx_bytes += self.charge(&op);
        if self.approx_bytes > self.max_bytes {
            self.poison(PoisonReason::TooLarge);
            return;
        }
        self.note_pushed(&op);
        if let Some(frame) = self.frames.last_mut() {
            frame.push(op);
        }
    }

    /// Tell the export site log an op is about to be recorded.
    fn note_pushed(&mut self, op: &Op) {
        let depth = self.frames.len();
        let Some(export) = self.export.as_mut() else {
            return;
        };
        let leaf = match op {
            Op::Fill { .. } | Op::Stroke { .. } => true,
            // `push_masked`'s wrapper: its one op was never pushed alone.
            Op::Layer { ops, mask, .. } => mask.is_some() && ops.len() == 1,
            Op::Text { .. } => false,
            Op::Shading(_) => true,
        };
        export
            .sites
            .pushed(depth, crate::export_sites::op_box(op), leaf);
    }

    /// Record a clipping path and return its id, **reusing an existing
    /// definition** when this one is identical.
    ///
    /// # Why deduplication here is correctness-shaped, not tidiness
    ///
    /// Because the replay builds one mask per *distinct id*, and a page
    /// applies vastly more clips than it defines. On the reference CAD sheet
    /// that ratio is **24,128 applications over ~40 distinct masks** — one
    /// path alone accounts for 97.3 % — and the painting path already
    /// exploits it via [`crate::clip_cache::ClipCache`], which is where the
    /// 99.83 % hit rate comes from.
    ///
    /// A recorder that pushed a fresh definition per `W n` would hand the
    /// replay 24,128 masks to build instead of 40, and each one is a
    /// region-sized buffer plus a `fill_path`. **Measured, before this table
    /// existed: 1.79 s per replayed frame at scale 1 against 0.71 s for a
    /// direct region render — the cache was 2.5x SLOWER than no cache.** It
    /// looked fine at scale 8, where the viewport is small enough that
    /// almost every op culls before its clip is ever requested, which is
    /// exactly the shape of measurement that ships a regression.
    ///
    /// # The key, and the risk it inherits deliberately
    ///
    /// `ClipCache::build_key` — the *same* hash the painting path
    /// deduplicates on, so the two agree by construction about what "the
    /// same clip" means — paired with the parent id, because two identical
    /// paths intersected with different incoming clips are different masks.
    ///
    /// It is a hash comparison with no confirming equality check, so a
    /// collision would alias two distinct clips. That is the risk the live
    /// clip cache already carries for the same reason (and documents at
    /// `ClipCache::build_key`); matching it is deliberate, because a
    /// recorder that deduplicated differently from the painter would make
    /// the two disagree about a mask, which is a worse failure than the one
    /// being avoided.
    pub(crate) fn push_clip(&mut self, def: ClipDef) -> ClipId {
        let key = def.path.as_deref().map(|path| {
            crate::clip_cache::ClipCache::build_key(
                path,
                def.rule,
                def.ctm,
                self.width,
                self.height,
            )
        });
        // An EMPTY clip is never deduplicated: it has no path to hash, and
        // there is nothing to gain — a page emits at most a handful.
        if let Some(hash) = key
            && let Some(existing) = self.seen_clips.get(&(hash, def.parent))
        {
            return *existing;
        }
        #[allow(clippy::cast_possible_truncation)]
        let id = ClipId(self.clips.len() as u32);
        self.approx_bytes +=
            std::mem::size_of::<ClipDef>() + def.path.as_deref().map_or(0, path_bytes);
        if let Some(hash) = key {
            self.seen_clips.insert((hash, def.parent), id);
        }
        self.clips.push(def);
        id
    }

    /// Mark the recording unusable, keeping the FIRST reason.
    pub(crate) fn poison(&mut self, reason: PoisonReason) {
        // Export mode never refuses: the reason becomes a COUNT in the
        // disclosure, and the site that raised it either paints into the
        // scratch (`export_scratch`) or falls through to its ordinary
        // recordable approximation.
        let depth = self.frames.len();
        let last = self
            .frames
            .last()
            .and_then(|f| f.last())
            .map(crate::export_sites::op_box);
        if let Some(export) = self.export.as_mut() {
            export.sites.poisoned(reason, depth, last);
            let t = &mut export.tally;
            match reason {
                PoisonReason::Shading => t.shadings_rasterised += 1,
                PoisonReason::SoftMask => t.soft_masks_kept += 1,
                PoisonReason::Overprint => t.overprint_approximated += 1,
                PoisonReason::NonSeparableBlend => t.nonseparable_approximated += 1,
                PoisonReason::NonIsolatedGroup => t.non_isolated_groups_isolated += 1,
                PoisonReason::ColorantBuffer => t.colorant_buffer_on_screen += 1,
                PoisonReason::TilingPattern => t.tiling_patterns += 1,
                // Neither can happen in export mode: the byte ceiling is
                // unlimited and the scale is checked before recording. A
                // future variant would land here too, and the honest
                // answer for an unknown reason is still to keep going.
                PoisonReason::TooLarge | PoisonReason::ScaleBeyondF32 => {}
            }
            return;
        }
        if self.poison.is_none() {
            self.poison = Some(reason);
        }
    }

    /// Hand a fallback site the export scratch to paint into, remembering
    /// the clip that will apply to what it paints (`Pass 248.1`).
    ///
    /// `None` in cache mode, which is the signal for the site to do what
    /// it always did (nothing, under a poison). A previous unharvested
    /// fallback is harvested FIRST so two consecutive shadings each get
    /// their own image under their own clip.
    pub(crate) fn export_scratch(&mut self, clip: Option<ClipId>) -> Option<&mut Pixmap> {
        self.export_scratch_for(clip, None)
    }

    /// [`Self::export_scratch`] for a shading: the harvested raster is
    /// paired with `source` in [`ExportRecording::shadings`], so a writer
    /// can draw the shading itself instead of its pixels.
    pub(crate) fn export_scratch_for(
        &mut self,
        clip: Option<ClipId>,
        source: Option<crate::gouraud::ShadingSource>,
    ) -> Option<&mut Pixmap> {
        self.harvest();
        let export = self.export.as_mut()?;
        export.pending_clip = clip;
        export.pending_shading = source;
        export.dirty = true;
        Some(&mut export.scratch)
    }

    /// Turn whatever a fallback site painted into the scratch into ONE
    /// `Op::Fill` carrying the painted bounding box as an image, then clear
    /// the scratch. A no-op unless the scratch was handed out since the
    /// last harvest, and a no-op if nothing was painted.
    pub(crate) fn harvest(&mut self) {
        let Some(export) = self.export.as_mut() else {
            return;
        };
        if !export.dirty {
            return;
        }
        export.dirty = false;
        let clip = export.pending_clip;
        let source = export.pending_shading.take();
        let w = export.scratch.width();
        let Some((x0, y0, x1, y1)) = painted_box(&export.scratch) else {
            return;
        };
        let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
        let Some(mut texels) = Pixmap::new(bw, bh) else {
            return;
        };
        {
            let src = export.scratch.pixels();
            let dst = texels.pixels_mut();
            for row in 0..bh {
                let s0 = ((y0 + row) * w + x0) as usize;
                let d0 = (row * bw) as usize;
                if let (Some(d), Some(s)) = (
                    dst.get_mut(d0..d0 + bw as usize),
                    src.get(s0..s0 + bw as usize),
                ) {
                    d.copy_from_slice(s);
                }
            }
        }
        export.scratch.fill(tiny_skia::Color::TRANSPARENT);
        let texels = Arc::new(texels);
        if let Some(source) = source {
            export.shadings.push((Arc::clone(&texels), source));
        }
        #[allow(clippy::cast_precision_loss)]
        let (fx, fy, fw, fh) = (x0 as f32, y0 as f32, bw as f32, bh as f32);
        let Some(rect) = tiny_skia::Rect::from_xywh(fx, fy, fw, fh) else {
            return;
        };
        let path = tiny_skia::PathBuilder::from_rect(rect);
        let op = Op::Fill {
            bounds: Some(DeviceBounds {
                left: fx,
                top: fy,
                right: fx + fw,
                bottom: fy + fh,
            }),
            path: Arc::new(path),
            brush: BrushSpec::raster(texels, Transform::from_translate(fx, fy)),
            rule: FillRule::Winding,
            // Already in device space: the scratch IS the page grid.
            ctm: Transform::identity(),
            clip,
        };
        // Direct push: `push` would call `harvest` again (harmless — the
        // dirty flag is down — but the recursion reads badly).
        self.approx_bytes += self.charge(&op);
        self.note_pushed(&op);
        if let Some(frame) = self.frames.last_mut() {
            frame.push(op);
        }
    }

    /// Record an elementary op that the graphics state has folded a
    /// §11.6.5 soft mask into (`Pass 248.1`).
    ///
    /// In paint mode the interpreter multiplies the soft mask into the
    /// object's clip MASK (§11.6.4.1: the mask value is the object's
    /// `q_m`). A recording carries clips as PATHS, so that coverage has
    /// nowhere to go — and until `Pass 248.1` it went nowhere silently.
    /// Export mode wraps the op in a one-op layer carrying the mask,
    /// which an SVG writes as `<mask>`; per op rather than per run of
    /// ops because that is the semantics (each object is masked
    /// individually, not the group of them). Cache mode is refused at
    /// the `gs` site by the interpreter.
    ///
    /// The layer shares the graphics state's own `Arc`, so a thousand glyphs
    /// under one mask share one allocation. Sharing the allocation is also
    /// what makes it safe: a cache keyed on the mask's ADDRESS, holding only
    /// a copy, let a freed mask's address be reused by the next glyph's
    /// different mask, which then recorded under the stale coverage —
    /// allocator-dependent, so SVG and EMF export varied from run to run.
    pub(crate) fn push_masked(&mut self, op: Op, mask: Option<&Arc<Mask>>) {
        let Some(mask) = mask else {
            self.push(op);
            return;
        };
        if self.export.is_none() {
            self.push(op);
            return;
        }
        let arc = Arc::clone(mask);
        self.push(Op::Layer {
            paint: LayerPaint {
                opacity: 1.0,
                blend: tiny_skia::BlendMode::SourceOver,
                nonseparable: None,
            },
            ops: vec![op],
            mask: Some(arc),
            isolated: true,
            knockout: false,
        });
    }

    /// The export tally so far (`ExportTally::default()` in cache mode).
    pub(crate) fn export_tally(&self) -> ExportTally {
        self.export
            .as_ref()
            .map_or_else(ExportTally::default, |e| e.tally)
    }

    /// Whether shown strings are to be wrapped in [`Op::Text`] (G033).
    pub(crate) fn keeps_text(&self) -> bool {
        self.export.as_ref().is_some_and(|e| e.keep_text)
    }

    /// The Unicode mapping registered for `font`: `None` if the font has
    /// not been registered, `Some(None)` if it has and has no mapping.
    pub(crate) fn text_font_unicode(
        &self,
        font: &Arc<crate::text::LoadedFont>,
    ) -> Option<Option<Arc<pdfcer_core::text_extract::ExtractFont>>> {
        let export = self.export.as_ref()?;
        export
            .text_fonts
            .iter()
            .find(|(f, _)| Arc::ptr_eq(f, font))
            .map(|(_, u)| u.clone())
    }

    /// Register `font`'s Unicode mapping, once.
    pub(crate) fn register_text_font(
        &mut self,
        font: &Arc<crate::text::LoadedFont>,
        unicode: Option<Arc<pdfcer_core::text_extract::ExtractFont>>,
    ) {
        if self.text_font_unicode(font).is_some() {
            return;
        }
        if let Some(export) = self.export.as_mut() {
            export.text_fonts.push((Arc::clone(font), unicode));
        }
    }

    /// Open a frame for one shown string's paints.
    pub(crate) fn begin_text(&mut self) {
        self.harvest();
        self.frames.push(Vec::new());
    }

    /// Close the frame [`Self::begin_text`] opened, wrapping what it holds
    /// in an [`Op::Text`]. A string that painted nothing (invisible
    /// modes, a hidden layer, only spaces) records nothing.
    pub(crate) fn end_text(&mut self, run: TextRunInfo) {
        self.harvest();
        let ops = self.frames.pop().unwrap_or_default();
        if ops.is_empty() {
            return;
        }
        self.push(Op::Text {
            run: Arc::new(run),
            ops,
        });
    }
}

/// A display list under construction.
///
/// A thin wrapper so `canvas` can hold `&mut Recorder` without importing
/// the op vocabulary, and so `record_page` can take the finished halves
/// apart without exposing the stack.
pub(crate) type Recorder = RecorderState;

impl Recorder {
    /// The refusal, if the walk hit one.
    pub(crate) const fn poison_reason(&self) -> Option<PoisonReason> {
        self.poison
    }

    /// Consume the recorder, yielding the root op list and the clip table.
    ///
    /// Any frames still open are a recorder bug rather than a document
    /// problem — `Canvas::layer` pops what it pushes — so they are
    /// flattened into the root rather than dropped, which fails visibly
    /// (wrong compositing) instead of invisibly (missing content).
    pub(crate) fn finish(mut self) -> (Vec<Op>, Vec<ClipDef>) {
        self.harvest();
        while self.frames.len() > 1 {
            let inner = self.frames.pop().unwrap_or_default();
            if let Some(outer) = self.frames.last_mut() {
                outer.extend(inner);
            }
        }
        (self.frames.pop().unwrap_or_default(), self.clips)
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use tiny_skia::{BlendMode, PathBuilder, Rect as SkRect};

    use crate::canvas::{Brush, BrushSpec};

    fn unit_fill() -> Op {
        let rect = SkRect::from_ltrb(0.0, 0.0, 1.0, 1.0).expect("unit rect");
        Op::Fill {
            path: Arc::new(PathBuilder::from_rect(rect)),
            brush: BrushSpec {
                brush: Brush::Solid {
                    rgba: [0, 0, 0, 255],
                },
                blend: BlendMode::SourceOver,
                anti_alias: true,
                cmyk: None,
                spots: Vec::new(),
                process_tints: None,
                all_colorants: None,
                overprint_process: None,
            },
            rule: FillRule::Winding,
            ctm: Transform::identity(),
            clip: None,
            bounds: None,
        }
    }

    /// The §10 ceiling actually fires, and does so **by name**.
    ///
    /// Driven against a deliberately tiny limit — see `RecorderState::max_bytes`
    /// for why the limit is a field.
    #[test]
    fn the_size_ceiling_refuses_rather_than_growing() {
        let mut rec = Recorder::new(100, 100);
        rec.max_bytes = std::mem::size_of::<Op>() * 2;

        for _ in 0..64 {
            rec.push(unit_fill());
        }

        assert_eq!(
            rec.poison_reason(),
            Some(PoisonReason::TooLarge),
            "crossing the ceiling must poison the recording by name"
        );
        let (ops, _) = rec.finish();
        assert!(
            ops.len() < 64,
            "ops recorded after the refusal are dropped, not stored; got {}",
            ops.len()
        );
    }

    /// The control: the same 64 ops under the real ceiling are all kept, so
    /// the test above is measuring the ceiling and not some other refusal.
    #[test]
    fn the_size_ceiling_does_not_fire_on_an_ordinary_page() {
        let mut rec = Recorder::new(100, 100);
        for _ in 0..64 {
            rec.push(unit_fill());
        }
        assert_eq!(rec.poison_reason(), None);
        let (ops, _) = rec.finish();
        assert_eq!(ops.len(), 64);
    }

    fn image_fill(texels: &Arc<Pixmap>) -> Op {
        let rect = SkRect::from_ltrb(0.0, 0.0, 1.0, 1.0).expect("unit rect");
        Op::Fill {
            path: Arc::new(PathBuilder::from_rect(rect)),
            brush: BrushSpec::raster(Arc::clone(texels), Transform::identity()),
            rule: FillRule::Winding,
            ctm: Transform::identity(),
            clip: None,
            bounds: None,
        }
    }

    /// An image painted twice costs its texels once; a second image costs
    /// its own.
    #[test]
    fn each_distinct_image_is_charged_once() {
        let a = Arc::new(Pixmap::new(100, 100).expect("pixmap"));
        let b = Arc::new(Pixmap::new(100, 100).expect("pixmap"));
        let texels = a.data().len();
        let op = op_bytes(&image_fill(&a));
        let mut rec = Recorder::new(100, 100);
        rec.push(image_fill(&a));
        let once = rec.approx_bytes;
        rec.push(image_fill(&a));
        let twice = rec.approx_bytes;
        rec.push(image_fill(&b));
        assert_eq!(once, op + texels);
        assert_eq!(twice - once, op);
        assert_eq!(rec.approx_bytes - twice, op + texels);
    }

    #[test]
    fn the_list_budget_is_a_quarter_of_the_shells() {
        assert_eq!(display_list_budget(&DecodeLimits::new(1 << 30)), 256 << 20);
        assert_eq!(display_list_budget(&DecodeLimits::new(3)), 0);
    }

    /// A layer's contents are charged to the ceiling too.
    ///
    /// Worth its own case because `Op::Layer`'s own `size_of` says nothing
    /// about the vector hanging off it — the natural way to write the
    /// accounting misses exactly this, and the failure mode is a page of
    /// deeply nested groups slipping past the guard.
    #[test]
    fn a_layers_contents_count_towards_the_ceiling() {
        let bare = op_bytes(&Op::Layer {
            paint: LayerPaint {
                opacity: 1.0,
                blend: BlendMode::SourceOver,
                nonseparable: None,
            },
            ops: Vec::new(),
            mask: None,
            isolated: true,
            knockout: false,
        });
        let loaded = op_bytes(&Op::Layer {
            paint: LayerPaint {
                opacity: 1.0,
                blend: BlendMode::SourceOver,
                nonseparable: None,
            },
            ops: vec![unit_fill(), unit_fill()],
            mask: None,
            isolated: true,
            knockout: false,
        });
        assert!(
            loaded > bare,
            "a layer holding two fills must cost more than an empty one \
             ({loaded} vs {bare})"
        );
    }

    /// Clip definitions are deduplicated, which is what keeps a replay's
    /// mask count near 40 instead of near 24,000 on the reference sheet.
    #[test]
    fn an_identical_clip_is_recorded_once() {
        let rect = SkRect::from_ltrb(0.0, 0.0, 10.0, 10.0).expect("rect");
        let def = || ClipDef {
            path: Some(Arc::new(PathBuilder::from_rect(rect))),
            rule: FillRule::Winding,
            ctm: Transform::identity(),
            parent: None,
        };
        let mut rec = Recorder::new(100, 100);
        let a = rec.push_clip(def());
        let b = rec.push_clip(def());
        assert_eq!(
            a, b,
            "the same clip under the same parent is one definition"
        );

        // ...but not across DIFFERENT parents, because the intersected mask
        // differs even when the path does not.
        let nested = ClipDef {
            parent: Some(a),
            ..def()
        };
        assert_ne!(rec.push_clip(nested), a);
        assert_eq!(rec.clips.len(), 2);
    }

    /// A soft-masked op in an export recording carries the graphics
    /// state's own mask allocation, so two glyphs with different masks
    /// can never be recorded against the same mask. A recorder that
    /// copied the mask and keyed the copy on the source's address let a
    /// freed mask's address be reused by the next glyph's mask, and SVG
    /// and EMF export varied between runs.
    #[test]
    fn a_masked_export_layer_shares_the_graphics_state_mask() {
        let mut rec = Recorder::new_for_export(8, 8).expect("export recorder");
        let first = Arc::new(Mask::new(8, 8).expect("mask"));
        let second = Arc::new(Mask::new(8, 8).expect("mask"));
        rec.push_masked(unit_fill(), Some(&first));
        rec.push_masked(unit_fill(), Some(&second));
        let (ops, _) = rec.finish();
        let masks: Vec<Arc<Mask>> = ops
            .iter()
            .filter_map(|op| match op {
                Op::Layer { mask, .. } => mask.clone(),
                _ => None,
            })
            .collect();
        assert_eq!(masks.len(), 2, "one masked layer per op");
        assert!(Arc::ptr_eq(&masks[0], &first));
        assert!(Arc::ptr_eq(&masks[1], &second));
    }
}
