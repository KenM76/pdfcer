//! A **subtractive (CMYK) compositing buffer** — ISO 32000-1 §11.7.2,
//! §11.6.6, §11.4.7, §11.3.4.
//!
//! # Why this module exists
//!
//! Until `Pass 97.1e` every buffer in this crate was a
//! `tiny_skia::Pixmap`: 8-bit **premultiplied sRGB**, one alpha channel,
//! three additive components. That is a correct raster target and it is
//! the wrong *model* for a document whose blending colour space is
//! subtractive, and the standard says so three times, in `shall` strength:
//!
//! 1. **§11.7.2** — a graphics object whose colour space is not equivalent
//!    to the group's **shall** be converted to the group's space, and all
//!    blending and compositing computations **shall** be done in that
//!    space.
//! 2. **§11.6.6** — painting operators **shall** convert source colours to
//!    the group colour space **before compositing objects into the group**.
//! 3. **§11.4.7** — all page-level compositing **shall** be done in the
//!    page's default blending colour space, and the entire result **shall**
//!    then be converted to the device's native space.
//!
//! ISO 32000-1:2008 §11.7.2 NOTE 1 states the rationale in the free
//! edition, and it is worth quoting because it is this module's entire
//! justification:
//!
//! > "After all the artwork has been placed on the page, the conversion
//! > from the group's colour space to the page's device colour space will
//! > be done as the last step, without any further transparency
//! > compositing. … the reason for adopting it is to avoid the loss of
//! > colour information and the introduction of errors resulting from
//! > unnecessary colour space conversions."
//!
//! (That NOTE was **deleted** in ISO 32000-2:2020 — the requirement
//! survives, the explanation does not. Cite the 2008 text.)
//!
//! # The measurement that made this a Pass rather than a nicety
//!
//! On the print-conformance suite, **13 of 51 files declare a subtractive
//! blending space and 107 of 107 blend-mode applications ran in the wrong
//! one** — 100 %. Every transparency patch in that suite declares
//! `/Group /CS /DeviceCMYK` on the **page**, so no amount of per-object
//! correctness reaches them. On `fixtures/external` (4,012 files) the same
//! census finds 15 files and 2 wrong blends — and **both** of those are
//! veraPDF transparency *conformance* fixtures, so **zero organic
//! documents in a 4,012-file corpus are affected**. This buffer buys
//! prepress conformance, not a better-looking corpus, and the render
//! parity buckets are expected **not** to move.
//!
//! # The round trip this exists to delete, measured
//!
//! `DeviceCMYK 0 1 0 0` painted into the sRGB buffer and recovered from it
//! comes back as `(0, 0.995, 0.409, 0.071)`. The `Y = 0.41` is not a
//! rounding error; ISO 32000-1 §8.6.5.7 NOTE 2 names the 4→3→4 trip by
//! hand as "unnecessary and results in a loss of fidelity in the black
//! component". `pdfcer_render::overprint::composite` performs exactly that trip
//! on every overprinted pixel today, and its own doc comment concedes it:
//! "a real n-channel buffer remains the eventual fix". This is that
//! buffer, for `N = 4`.
//!
//! # What is here, and what deliberately is not
//!
//! Here: the buffer type, the per-pixel accessors, the two compositing
//! entry points (a coverage mask with one solid colorant, and an sRGB
//! pixmap bridged in), and the §11.4.7 collapse.
//!
//! **Not** here: the compositing arithmetic itself — that is
//! [`crate::compositor::composite_element_cmyk`] and
//! [`crate::compositor::Blend::apply_subtractive`], written and tested one
//! Pass earlier and deliberately left as pure per-pixel functions that
//! know nothing about buffers. **Not** here: spot colorants. Four
//! components rather than a runtime `N` is a decision recorded on
//! [`crate::compositor::PixelCmyk`] — the leading deliverable is the
//! *blending space*, which is `DeviceCMYK` for every file that matters
//! here, and a runtime-`N` buffer wants a different storage layout again.
//! Building `N` now would fuse two questions that fail independently.
//!
//! # Three traps this module is shaped around
//!
//! ## 1. The collapse order is convert-then-flatten, not flatten-then-convert
//!
//! §11.4.7 requires that the page group's result be converted to the
//! device's native colour space **before being composited with the
//! context-dependent backdrop**. The media-white composite
//! `C = (1 − α_g)·W + α_g·C_g` therefore sits on the **far side** of the
//! CMYK→sRGB conversion, in the destination space.
//!
//! This is not academic. The conversion is non-affine (it clamps, and it
//! is a fitted lattice), so the two orders give different pixels and
//! **both look like a page**. [`CmykBuffer::to_srgb_over_white`] does them
//! in the required order and its test pins the distinction.
//!
//! *(Sourced from `icccer`, 2026-08-21, checked clause-by-clause against
//! both ISO editions with two independent extraction engines. The ISO
//! 32000-2 errata are unapplied PDF annotations in the sponsored copy, so
//! a naive text extraction returns the uncorrected standard — none of
//! §11.3.4, §11.4.7, §11.7.2, §11.7.4.2 or §11.7.4.3 carries an erratum.)*
//!
//! ## 2. A zeroed subtractive buffer is WHITE, and that is a real trap
//!
//! §8.6.4.4 gives `DeviceCMYK` an **initial colour of `[0 0 0 1]`** — pure
//! black. So `memset(0)` over the colorant planes yields **no ink**, which
//! is *white paper*, and a luminosity soft mask built over such a buffer
//! comes out **inverted**. The same zero fill is correct in sRGB and wrong
//! in CMYK, which is exactly why the trap appears at this boundary and
//! nowhere earlier.
//!
//! [`CmykBuffer::new`] zero-fills anyway, and that is **safe for a reason
//! that must not be generalised**: it also zeroes `alpha`, and a pixel at
//! `α = 0` has, per §11.3.2, an *undefined* colour that every formula in
//! [`crate::compositor`] multiplies by its own zero alpha. The zero fill
//! is an initialiser for a **transparent** buffer, not for an opaque one.
//! Any future code that wants an *opaque* subtractive backdrop —
//! a soft-mask group's `/BC`, a non-isolated group's initial backdrop —
//! must set `[0, 0, 0, 1]` explicitly and must not reach for
//! [`CmykBuffer::new`].
//!
//! ## 3. The element type is `f32`, and the reason is a division
//!
//! §11.4.4's backdrop removal contains a single `1/α_gn`. At
//! `α_gn = 0.02` a half-level 8-bit error becomes **25 levels** — which is
//! why every production engine's 8-bit buffer either flattens
//! non-isolated groups or accepts the artefact, and pdfcer is fixing
//! precisely the non-isolated case. `f32`'s equivalent amplified error at
//! the same point is about `1.5e-6`, roughly **1/2600th of a single 8-bit
//! level**, and the final quantisation to 8 bits dominates the error
//! budget by three orders of magnitude.
//!
//! `f64` was considered and declined on 2026-08-21: it doubles memory and
//! halves SIMD lane count to shrink an error that is already invisible.
//! The one argument for it — `icccer`'s evaluation surface is `f64`-only —
//! does not survive, because widening `f32`→`f64` is **exact** and happens
//! once per pixel at the collapse, not inside the blend loop. [`Chan`] is
//! the single place that decision lives, so revisiting it is a one-line
//! change rather than a sweep.
//!
//! # Storage layout: plane-major
//!
//! The four colorants and the alpha are **five contiguous planes**, not an
//! interleaved array of structs. Measured on this machine (i9-10900KF,
//! archived under `D:\Dev\Rag-Specialized\Compositor\bench\`), plane-major
//! beats pixel-major on **every** kernel at **every** channel count:
//! fill 3.0–5.4×, group composite 2.6–3.7×, whole-plane op 3.8–10.3×. The
//! folk rule — "per-pixel operations want interleaved" — does not survive
//! a runtime channel count, because the compiler cannot vectorise across a
//! stride it does not know. `N = 4` here is a compile-time constant and
//! would not suffer that, but the *next* buffer (spot planes) is runtime-N
//! and this layout is what it needs, so adopting it now costs nothing and
//! avoids a rewrite.
//!
//! [`crate::compositor::PixelCmyk`] stays the **accessor view**: the
//! arithmetic is written against one pixel, the storage is written against
//! one plane, and [`CmykBuffer::pixel`] / [`CmykBuffer::set_pixel`] are
//! the only two places that know both.

use tiny_skia::{Mask, Pixmap};

use crate::compositor::{
    Blend, PixelCmyk, composite_element_cmyk, composite_element_knockout_cmyk, remove_backdrop_cmyk,
};

mod composite;
mod group;
mod output;
mod spots;
use composite::*;
use group::*;
use output::*;
use spots::*;
pub use spots::{SPOT_LUT_SIZE, SpotLut, SpotPlane, SpotRefusal, SpotSource};

/// The buffer's element type.
///
/// **This alias is the whole `f32`-vs-`f64` decision**, deliberately in
/// one place so that revisiting it is a single edit and not a sweep. See
/// the module documentation's trap 3 for the numbers behind the choice.
///
/// Consequences of changing it, so they are not rediscovered:
///
/// - Memory scales linearly. At `N = 4` plus alpha the buffer costs
///   `5 × size_of::<Chan>()` bytes per pixel — **20 B/px** at `f32`,
///   **40 B/px** at `f64`. A US-Letter page at 300 DPI is 8.4 M pixels,
///   so 161 MiB against 321 MiB. `MAX_CMYK_BUFFER_BYTES` is expressed in
///   bytes, not pixels, so the ceiling adjusts itself.
/// - [`CmykBuffer::to_srgb_over_white`] converts through
///   [`pdfcer_color::color::cmyk_to_srgb_with`], whose surface is `f32`; a
///   `f64` buffer would narrow there. Narrowing is lossy, widening is not.
pub type Chan = f32;

/// `plane[idx]`, or `0.0` (no ink, transparent) past the plane's end.
#[inline]
fn at(plane: &[Chan], idx: usize) -> Chan {
    plane.get(idx).copied().unwrap_or(0.0)
}

/// `plane[idx] = value`, dropped past the plane's end.
#[inline]
fn put(plane: &mut [Chan], idx: usize, value: Chan) {
    if let Some(slot) = plane.get_mut(idx) {
        *slot = value;
    }
}

/// The largest buffer this module will allocate **when nobody says
/// otherwise**, in bytes. Re-exported as
/// [`DEFAULT_MAX_CMYK_BUFFER_BYTES`], which is where a consumer
/// reads it.
///
/// Equal to `pdfcer_render::display_list::display_list_budget` at the 32-bit
/// fallback budget, so the two page-sized ceilings agree there.
///
/// # Why a ceiling at all
///
/// `docs/ARCHITECTURE.md` §10: no untrusted-input-sized allocation without
/// a ceiling. Page dimensions come from the file. At 20 B/px this permits
/// 13.4 M pixels — a US-Letter page up to roughly 375 DPI, or A0 at 96 DPI
/// — and refuses beyond that.
///
/// # Why it is a DEFAULT rather than a limit, since `Pass 132.0`
///
/// The clause above says *untrusted-input-sized*. A **page** is untrusted
/// input; an **operator naming a number** is not, and the two were conflated
/// for as long as this constant was the only answer. The consequence was
/// operator-visible and was reported by the shell building a viewer against
/// this crate: the same page rendered different colours at different zooms,
/// crossing this ceiling at about 518 % on A4, with very nearly a factor of
/// four between it and `pdfcer_render::MAX_PIXMAP_EDGE` (1946 % on the same page)
/// where a whole-page raster is permitted but will not composite in ink.
///
/// So [`CmykBuffer::new`] takes the ceiling as an argument, this constant is
/// what an unset one resolves to, and the operator can raise it with no cap —
/// the same ruling that governs `max_zoom_percent`, in the operator's own
/// words: *"it is up to the user to determine how much of a performance hit
/// they want to take."* What protects the process from an over-ambitious
/// number is `CmykBuffer::try_planes`, which asks the allocator rather than
/// asserting, so a ceiling the machine cannot honour becomes the same
/// disclosed refusal as a ceiling the page exceeded.
///
/// # What happens at the ceiling, and why it is not an error
///
/// The caller falls back to the ordinary sRGB path and **discloses that it
/// did** (`cmyk_buffer_refused`). That is the honest outcome: a page
/// rendered in the wrong blending space is a known, counted approximation
/// that pdfcer has shipped for its entire life, whereas a failed render is
/// a regression. Project rule 4 — the fallback prints what it did.
pub const DEFAULT_MAX_CMYK_BUFFER_BYTES: usize = 256 * 1024 * 1024;

/// Bytes of storage per pixel: four colorant planes plus alpha.
/// Re-exported as `pdfcer_render::CMYK_BYTES_PER_PIXEL`.
///
/// **Excludes spot planes**, which are allocated lazily and per page — see
/// `CmykBuffer::spots`. A page that names two spot colorants costs
/// `BYTES_PER_PIXEL + 2 * size_of::<Chan>()`, and that arithmetic lives in
/// [`CmykBuffer::spot_index`] where the allocation actually happens rather
/// than in this constant, which answers "what does an ordinary page cost".
pub const BYTES_PER_PIXEL: usize = 5 * core::mem::size_of::<Chan>();

/// Resolve a caller's optional ceiling to the number of bytes actually
/// enforced.
///
/// One function, so that "unset means the default" is answered in exactly
/// one place and the public `pdfcer_render::max_cmyk_composite_pixels` and the
/// private allocator cannot come to disagree about it.
pub const fn resolve_max_bytes(max_bytes: Option<usize>) -> usize {
    match max_bytes {
        Some(b) => b,
        None => DEFAULT_MAX_CMYK_BUFFER_BYTES,
    }
}

/// A page- or group-sized **subtractive** compositing buffer.
///
/// # Model
///
/// Five plane-major buffers of [`Chan`], each `width × height` long and
/// indexed by `y * width + x` — the **same indexing `tiny_skia` uses for
/// its pixels and for a [`Mask`]'s coverage bytes**, which is what lets a
/// coverage mask rasterised by `tiny_skia` gate a composite computed here
/// without any coordinate translation. That correspondence is load-bearing
/// and is asserted by [`CmykBuffer::composite_mask`]'s debug assertion.
///
/// Colour is **un-premultiplied**, because `B(C_b, C_s)` is defined on
/// un-premultiplied values and premultiplying-then-blending is a different
/// function for every non-linear blend mode. `tiny_skia` stores
/// premultiplied and pays a divide on every read; this buffer pays the
/// memory instead.
///
/// # What this type deliberately does NOT carry
///
/// **Shape (`f`) as a plane separate from alpha (`α`).** §11.4.6 requires
/// it — "the separate shape value shall be computed in any group that is
/// subsequently used as an element of a knockout group" — and the
/// requirement is real, because §11.4.8's knockout formula reads `(1 − f_s)`
/// where the ordinary formula reads `(1 − α_s)`, and `α = f × q` makes
/// those differ wherever opacity is below 1.
///
/// It is omitted **here, at page scope, on a specific argument**: the page
/// group is never an *element* of anything (§11.4.7 makes it the outermost
/// group and composites it directly onto the medium), so no knockout
/// formula ever reads its shape. A **group** buffer is a different case
/// and the plane must be added when CMYK groups land — which is `Pass
/// 97.1f`, named here so the omission cannot be mistaken for an oversight.
/// `pdfcer_render::canvas::KnockoutTarget` already carries `group_shape` as a
/// separate plane for exactly this reason and is the model to copy.
#[derive(Debug, Clone)]
pub struct CmykBuffer {
    /// Device width in pixels.
    width: u32,
    /// Device height in pixels.
    height: u32,
    /// The four colorant planes, `[C, M, Y, K]`, each `width × height`.
    ///
    /// Subtractive **tints** in `0.0..=1.0`: `0.0` is no ink, `1.0` is
    /// full ink. Note this is the opposite polarity from every additive
    /// plane in this crate, and it is why `pdfcer_render::compositor::BlendSpace`
    /// is a type rather than a flag.
    planes: [Vec<Chan>; 4],
    /// The alpha plane, `0.0..=1.0`, `width × height`.
    alpha: Vec<Chan>,
    /// This page's SPOT colorant planes, in roster order, each
    /// `width × height` subtractive tints in `0.0..=1.0`.
    ///
    /// Index `i` here is index `i` of [`PixelCmyk::s`]. The roster is
    /// bounded by [`crate::compositor::MAX_SPOTS`]; a page naming more
    /// colorants than that flattens the surplus and says so
    /// ([`Self::spots_flattened`]).
    ///
    /// # Grown LAZILY, at first use, and that is a correctness argument
    /// rather than an optimisation
    ///
    /// A plane created part-way through a page is all zeros for everything
    /// painted before it existed — and **zero is the right value**, because
    /// "no ink of this colorant" is exactly true of every mark laid down
    /// before the document first named it. There is nothing to
    /// back-fill and nothing to correct.
    ///
    /// That property is what removes an entire sub-system. The obvious
    /// design is a pre-pass over the page's `/Resources` to enumerate every
    /// `Separation` and `DeviceN` before rendering starts, so the buffer can
    /// be sized once. Such a pre-pass has to recurse into form XObjects,
    /// patterns, annotation appearance streams and Type 3 glyph procedures
    /// to be complete — and any colorant it *missed* would be silently
    /// flattened, with no signal, because a roster is only checkable against
    /// the render it was built for.
    ///
    /// Allocating on first use is complete **by construction**: a colorant
    /// gets a plane exactly when a paint asks for one, so there is no
    /// enumeration to be incomplete.
    ///
    /// # Why a `Vec` here and a fixed array in [`PixelCmyk`]
    ///
    /// They answer different questions. `PixelCmyk` is a transient value —
    /// one pixel in flight — so a fixed array keeps it `Copy` and costs
    /// nothing that outlives the call. This is per-page STORAGE, where an
    /// unused plane is 4 bytes × every pixel of real memory: at 300 DPI on
    /// US Letter, provisioning all four unconditionally would need 289 MiB
    /// against the 256 MiB default ceiling and the buffer would be REFUSED
    /// outright, on pages that name no spot colorant at all — 98.6 % of a
    /// 4,023-file corpus.
    spots: Vec<SpotPlane>,
    /// Distinct colorants this page named that could **not** be given a
    /// plane, because the roster was already at
    /// [`crate::compositor::MAX_SPOTS`] or the allocation would have
    /// crossed [`Self::max_bytes`].
    ///
    /// A **disclosure** counter, not a shortfall to hide: those colorants
    /// still paint, through the flattening that predates spot planes, so
    /// the page is not wrong in the way a missing paint would be — it is
    /// approximate in a way the operator is entitled to know about, which
    /// is project rule 4 applied to a resource limit.
    spots_flattened: Vec<(Box<[u8]>, SpotRefusal)>,
    /// Pixels whose colour reached this buffer through the sRGB bridge
    /// rather than as authored colorants.
    ///
    /// A **disclosure** counter, not a shortfall: an image is decoded to
    /// sRGB texels long before it reaches a canvas, so bridging it is the
    /// only thing that can be done at this Pass and the count is how the
    /// operator learns the page was not composited entirely from authored
    /// ink. Read out by [`CmykBuffer::bridged_pixels`].
    bridged: u64,
    /// Transparency groups on this page that could **not** be composited
    /// natively in ink, for either of two reasons.
    ///
    /// | case | what is lost |
    /// |---|---|
    /// | a **knockout** group (§11.4.6) | its interior runs in sRGB and its result is converted back; §11.4.6's own semantics are preserved, the blending space inside it is not |
    /// | a **non-isolated** group (§11.4.4) | it is composited as if isolated: its backdrop is dropped and §11.4.4's backdrop removal is skipped |
    ///
    /// An ordinary isolated group is **not** counted here, because since
    /// `Pass 97.1e` it gets a child [`CmykBuffer`] and no conversion
    /// happens at its boundary at all.
    ///
    /// This is a shortfall, not a cost. Both cases are `Pass 97.1f`'s work
    /// and both are measurable: routing the suite knockout patch
    /// `PCS1_161` through the sRGB path costs it two traps against its
    /// pre-Pass baseline, and that number is the one to watch when the
    /// native knockout target lands.
    groups_approximated: u64,
    /// Image brushes that reached a subtractive paint through a path that
    /// cannot bridge them.
    ///
    /// Reachable only from a replayed display list, which is refused on a
    /// subtractive page — so this should always be zero, and it is counted
    /// rather than asserted because "unreachable" claims decay and a
    /// counter that stays zero costs nothing.
    unbridged_images: u64,
    /// Pixels composited straight from a `DeviceCMYK` image's own colorants,
    /// with no conversion in either direction.
    ///
    /// The complement of `Self::bridged`: together they say how much of a
    /// subtractive page kept its ink and how much passed through sRGB.
    native_images_pixels: u64,
    /// The `DeviceCMYK` → sRGB rendering intent this buffer converts with.
    ///
    /// # Why the buffer owns it rather than taking it per call
    ///
    /// Because it is consulted from **two** places that are far apart —
    /// the §11.4.7 collapse at the end of the page, and the backdrop
    /// hand-off to every nested group ([`CmykBuffer::snapshot_srgb_backdrop`]) —
    /// and those two must not be able to disagree. A group composited over
    /// a backdrop converted one way, then collapsed another way, produces a
    /// seam at the group's own edge: correct inside, correct outside,
    /// wrong along the boundary. Threading the intent through
    /// `Canvas::group` and `Canvas::knockout_group` as a parameter would
    /// make that possible; storing it here does not.
    ///
    /// ISO 32000-2 §11.4.7 asks for `RelativeColorimetric` on the final
    /// conversion "unless the processor has an implementation-dependent way
    /// of specifying otherwise". This setting is that way.
    intent: pdfcer_color::color::CmykIntent,
    /// The allocation ceiling this buffer was created under, in bytes,
    /// already resolved (never `None`).
    ///
    /// # Why it is carried on the buffer rather than passed at each call
    ///
    /// For the same reason [`Self::intent`] is: every child buffer a
    /// transparency group needs is made from its parent
    /// ([`Self::take_child`], `Canvas::knockout_group_cmyk`), and a child
    /// allocated under a *different* ceiling than its parent would be a
    /// group that silently declines to composite on a page that was already
    /// paid for. Storing it makes that unrepresentable; threading it through
    /// the canvas as a parameter would make it a call site's job to
    /// remember.
    max_bytes: usize,
    /// The §11.4.6 knockout state, when this buffer **is** a knockout
    /// group's accumulator.
    ///
    /// `None` is the ordinary case and costs one `Option` discriminant.
    /// `Some` changes what every composite on this buffer means — §11.4.8
    /// replaces §11.4.4 — which is why it lives here rather than as a flag
    /// a call site could forget to consult.
    knockout: Option<Box<KnockoutPlanes>>,
    /// A page-sized coverage mask, **reused across every paint**.
    ///
    /// THIS FIELD IS A PERFORMANCE FIX FOR A REGRESSION THIS MODULE
    /// SHIPPED, and the number is worth carrying because the mistake was
    /// documented-and-deferred rather than overlooked.
    ///
    /// `Pass 97.1e` allocated a fresh `Mask::new(page)` per paint. Its own
    /// module documentation said so, cited pdfcer's measurement of that
    /// allocation at **259 µs**, and deferred the fix on the grounds that
    /// bundling a layout optimisation into a correctness Pass makes two
    /// kinds of regression indistinguishable. That reasoning was sound and
    /// the arithmetic behind it was never done: **every glyph is a fill**,
    /// a text-heavy page has thousands, and the per-paint cost was not one
    /// page-sized pass but roughly four — allocate, zero, copy the clip
    /// (`to_vec`), and multiply, each over the whole page regardless of
    /// how small the mark was.
    ///
    /// Measured on the suite combined document at scale 2 (1224×1584):
    /// page 1 went from **632 ms to 3,713 ms**, a 5.9× slowdown on a page
    /// carrying a *single* transparency group — so the cost tracked the
    /// paint count, not the group count.
    ///
    /// ⇒ The deferral was right about the risk and wrong about the size.
    /// "Defer the optimisation" is only safe when somebody has multiplied
    /// the per-unit cost by the unit count.
    coverage: Option<Mask>,
    /// The rectangle this buffer has actually been written in, as
    /// `(x0, y0, x1, y1)` with the upper bounds exclusive — or `None` when
    /// nothing has been written at all.
    ///
    /// # Why a group buffer needs this, with the number
    ///
    /// A transparency group gets a **page-sized** child buffer, because its
    /// contents are drawn under the same CTM as its parent and a smaller
    /// buffer would need a translation threaded through every paint site
    /// and every clip mask. That is the right call and it has a
    /// consequence: compositing the child back walked the **whole page**,
    /// per group.
    ///
    /// Measured on the suite combined document at scale 2 (1224×1584,
    /// 1.94 M pixels): page 1 carries **1** group and renders in 330 ms;
    /// page 2 carries **142** and rendered in 3,445 ms. That is ≈ 22 ms
    /// per group, for groups whose artwork is a swatch a few hundred
    /// pixels across.
    ///
    /// A group's result can only be non-transparent where something was
    /// painted, so tracking that rectangle turns an O(page) merge into an
    /// O(mark) one — and `None` means the group painted nothing, which is
    /// then free rather than a full-page scan of zeroes.
    ///
    /// ⇒ Same shape as the per-paint coverage mask this buffer already
    /// learned once today: **page-sized work for mark-sized content**. It
    /// is worth asking of every remaining loop in this module.
    dirty: Option<(u32, u32, u32, u32)>,
    /// One spare child buffer, kept for the next transparency group.
    ///
    /// # Why, with the measurement that forced it
    ///
    /// Every transparency group gets a page-sized child buffer, and at
    /// 1224×1584 that is five `f32` planes — **38.8 MB** — allocated,
    /// zeroed and dropped **per group**. suite page 2 carries 142 groups.
    ///
    /// Measured per-group cost against page area, which is what identified
    /// it (the first hypothesis — that the full-page *merge* was the cost —
    /// was tested by bounding the merge to a dirty rectangle and bought
    /// only 9 %, so it was wrong):
    ///
    /// | scale | page area | ms per group |
    /// |---|---|---:|
    /// | 0.5 | 1× | 2.76 |
    /// | 1.0 | 4× | 4.49 |
    /// | 2.0 | 16× | **16.68** |
    ///
    /// Cost tracks area, sub-linearly — the signature of allocation and
    /// page-faulting rather than of a per-pixel loop. At scale 2 that is
    /// 2.4 s of page 2's 2.66 s.
    ///
    /// # Why ONE spare and not a pool
    ///
    /// Groups on a page are overwhelmingly **siblings** — 142 of them in
    /// sequence, not 142 deep — so a single spare handed back and forth
    /// covers the common case exactly. Nesting still allocates, once per
    /// level, which is `O(depth)` and is what §11.4's own memory
    /// discussion says to expect.
    ///
    /// # What makes reuse cheap, and it is the previous fix
    ///
    /// Handing a buffer back means clearing it, and clearing a page-sized
    /// buffer is the cost being avoided. It is affordable only because
    /// [`CmykBuffer::dirty`] says which rectangle was actually written —
    /// so the clear is `O(mark)`, not `O(page)`. The dirty rectangle
    /// bought little on its own and is what makes this possible.
    spare: Option<Box<Self>>,
}

impl CmykBuffer {
    /// Allocate a transparent buffer of `width × height`.
    ///
    /// # Returns
    ///
    /// `None` if the dimensions are zero, if `width × height` overflows
    /// `usize`, or if the buffer would exceed `MAX_CMYK_BUFFER_BYTES`.
    /// All three are **refusals, not errors** — see that constant's
    /// documentation for why the caller falls back and discloses rather
    /// than failing the render.
    ///
    /// # The zero fill, and the one thing it must not be read as
    ///
    /// Every plane starts at `0.0`, including alpha. That makes every
    /// pixel **transparent**, whose colour §11.3.2 declares undefined and
    /// which every formula in [`crate::compositor`] multiplies by its own
    /// zero alpha before reading.
    ///
    /// It does **not** make the buffer white, and it must never be reused
    /// as an initialiser for an *opaque* subtractive backdrop: §8.6.4.4
    /// gives `DeviceCMYK` an initial colour of `[0 0 0 1]`, so a zeroed
    /// colorant plane with a **non**-zero alpha would be white paper, and
    /// a luminosity soft mask built over it would be inverted. See the
    /// module documentation's trap 2.
    ///
    /// # `max_bytes`, and why refusing is a three-step ladder
    ///
    /// `None` means [`DEFAULT_MAX_CMYK_BUFFER_BYTES`]; `Some` is the
    /// operator's own ceiling, uncapped (see that constant's docs for the
    /// distinction between untrusted input and a number a person chose).
    ///
    /// Since the ceiling can now exceed what the machine has, three separate
    /// things can refuse, and all three return `None` so that the caller has
    /// exactly one fallback path to maintain:
    ///
    /// 1. degenerate or overflowing dimensions,
    /// 2. the **policy** ceiling — the number the operator or the default set,
    /// 3. the **allocator** — via `try_planes`, which asks rather
    ///    than asserts. Without step 3 an operator who names 64 GiB gets a
    ///    process abort out of `vec![0.0; n]`'s infallible allocation, which
    ///    is not a disclosure, is not recoverable, and would make the
    ///    uncapped setting a footgun instead of a choice.
    pub fn new(
        width: u32,
        height: u32,
        intent: pdfcer_color::color::CmykIntent,
        max_bytes: Option<usize>,
    ) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let max_bytes = resolve_max_bytes(max_bytes);
        let n = (width as usize).checked_mul(height as usize)?;
        if n.checked_mul(BYTES_PER_PIXEL)? > max_bytes {
            return None;
        }
        let planes = [
            try_planes(n)?,
            try_planes(n)?,
            try_planes(n)?,
            try_planes(n)?,
        ];
        Some(Self {
            width,
            height,
            planes,
            alpha: try_planes(n)?,
            // Empty, always. See `CmykBuffer::spots` for why a page's spot
            // roster is never provisioned up front.
            spots: Vec::new(),
            spots_flattened: Vec::new(),
            bridged: 0,
            groups_approximated: 0,
            unbridged_images: 0,
            native_images_pixels: 0,
            intent,
            max_bytes,
            knockout: None,
            // Allocated once, here, and reused by every paint for the life
            // of the buffer.
            coverage: Mask::new(width, height),
            dirty: None,
            spare: None,
        })
    }

    /// Device width in pixels.
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Device height in pixels.
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// How many pixels reached this buffer through the sRGB bridge.
    ///
    /// See `CmykBuffer::bridged` for why this is a disclosure rather
    /// than a shortfall.
    pub const fn bridged_pixels(&self) -> u64 {
        self.bridged
    }

    /// Record `n` pixels of a **solid paint** that reached this buffer through
    /// the sRGB bridge rather than as authored colorants (`Pass 165.0`).
    ///
    /// # Why this exists: the counter was under-reporting its own subject
    ///
    /// `Self::bridged` is documented as *"pixels whose colour reached this
    /// buffer through the sRGB bridge rather than as authored colorants"*, and
    /// `pdfcer_render::cmyk_paint::paint_solid_into_cmyk` says *"every such paint is
    /// counted by the buffer's own bridge counter."*
    ///
    /// **Neither was true for solid paints.** `bridged` was incremented only on
    /// the IMAGE path. A page whose every solid fill was reconstructed from
    /// flattened sRGB reported `cmyk_bridged_pixels=0` -- byte-identical to a
    /// page composited entirely from authored ink.
    ///
    /// Measured on a PDF/X-4 patch: 40 000 reconstructed pixels, counter `0`,
    /// output 23/41/35 counts from the authored colour. pdfcer approximated and
    /// reported that it had not, which is project rule 4 broken rather than an
    /// accuracy gap -- and an honest counter would have pointed at the cause in
    /// one render instead of six hypotheses.
    ///
    /// Taking a count rather than incrementing per pixel because the caller
    /// already has one: `composite_mask` returns the pixels it changed.
    pub fn record_bridged_solid(&mut self, n: u32) {
        self.bridged = self.bridged.saturating_add(u64::from(n));
    }

    /// How many transparency groups could not be composited natively. See
    /// the field's documentation for the two cases it covers.
    pub const fn groups_approximated(&self) -> u64 {
        self.groups_approximated
    }

    /// Fold a child buffer's disclosure counters into this one.
    ///
    /// A group's child buffer is part of the same page, so its bridged
    /// pixels and its own approximated sub-groups are the page's. Without
    /// this, a page whose every image sits inside a transparency group
    /// would report **zero** bridging — a disclosure that is not merely
    /// incomplete but exactly backwards, since that page is the one most
    /// affected.
    pub fn absorb_counters(&mut self, child: &Self) {
        for (colorant, reason) in &child.spots_flattened {
            note_flattened(self, colorant, *reason);
        }
        self.bridged = self.bridged.saturating_add(child.bridged);
        self.groups_approximated = self
            .groups_approximated
            .saturating_add(child.groups_approximated);
        self.unbridged_images = self.unbridged_images.saturating_add(child.unbridged_images);
        self.native_images_pixels = self
            .native_images_pixels
            .saturating_add(child.native_images_pixels);
    }

    /// Pixels that kept their authored ink (see `composite_cmyk_image`).
    pub const fn native_image_pixels(&self) -> u64 {
        self.native_images_pixels
    }

    /// How many image brushes could not be bridged at all.
    pub const fn unbridged_images(&self) -> u64 {
        self.unbridged_images
    }

    /// Record one transparency group that could not be composited
    /// natively in ink.
    pub const fn note_group_approximated(&mut self) {
        self.groups_approximated = self.groups_approximated.saturating_add(1);
    }

    /// Record one image brush that reached a paint path with no bridge.
    pub const fn note_unbridged_image(&mut self) {
        self.unbridged_images = self.unbridged_images.saturating_add(1);
    }

    /// Read one pixel into the standard's model. An `idx` outside this
    /// buffer reads as unpainted: every plane `0.0`.
    #[inline]
    pub fn pixel(&self, idx: usize) -> PixelCmyk {
        PixelCmyk {
            c: process_at(self, idx),
            s: read_spots(self, idx),
            a: at(&self.alpha, idx),
        }
    }

    /// Write one pixel, clamping every component into `[0, 1]`.
    ///
    /// # The clamp is not defensive tidiness
    ///
    /// §11.3.6's weighted average is exact in theory and `f32` in
    /// practice. A blend function such as `Difference`, handed values a
    /// hair outside `[0, 1]`, **compounds** rather than settles: the
    /// excess feeds the next composite, which produces a slightly larger
    /// excess. Clamping on write means every value this buffer ever hands
    /// back to a blend function is a legal colorant tint, so the drift has
    /// nowhere to accumulate.
    ///
    /// Note it clamps and does NOT mark dirty -- see `mark_dirty`
    /// for why that is the caller's job.
    ///
    /// An `idx` outside this buffer writes nothing, the counterpart of
    /// [`Self::pixel`]'s read.
    #[inline]
    pub fn set_pixel(&mut self, idx: usize, px: PixelCmyk) {
        for (plane, value) in self.planes.iter_mut().zip(px.c) {
            put(plane, idx, value.clamp(0.0, 1.0));
        }
        // Spot planes clamp on exactly the same argument as the process
        // ones -- a spot tint feeds the same blend functions and compounds
        // the same way out of range. Zipped rather than indexed so a
        // `PixelCmyk` carrying more spots than this page has a roster for
        // simply drops the surplus, which is the correct behaviour for a
        // value that reached here from a buffer with a longer roster (a
        // transparency group's child, say).
        for (plane, value) in self.spots.iter_mut().zip(px.s.iter()) {
            put(&mut plane.tint, idx, value.clamp(0.0, 1.0));
        }
        put(&mut self.alpha, idx, px.a.clamp(0.0, 1.0));
    }
}

/// A zero-filled plane of `n` elements, or `None` if the allocator
/// cannot supply one.
///
/// # Why this exists rather than `vec![0.0; n]`
///
/// `vec!` allocates **infallibly**: on failure it calls the allocation
/// error handler, which aborts the process. That was acceptable while
/// the only reachable size was bounded by a 256 MiB compile-time
/// constant. It stopped being acceptable the moment the ceiling became
/// the operator's to set, because a number they can raise is a number
/// they can raise past their RAM — and pdfcer's answer to "this buffer
/// will not fit" is a documented, counted fallback
/// (`cmyk_buffer_refused`), not a crash with no page rendered.
///
/// `try_reserve_exact` + `resize` is the fallible pair. `resize` on a
/// vector whose capacity is already reserved does not reallocate, so the
/// fill cannot introduce a second, infallible allocation behind it.
fn try_planes(n: usize) -> Option<Vec<Chan>> {
    let mut v: Vec<Chan> = Vec::new();
    v.try_reserve_exact(n).ok()?;
    v.resize(n, 0.0);
    Some(v)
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
    use pdfcer_color::color::CmykIntent;

    /// A page-sized coverage mask that is fully covered inside `region`.
    fn full_mask(w: u32, h: u32) -> Mask {
        let mut m = Mask::new(w, h).unwrap();
        for b in m.data_mut() {
            *b = 255;
        }
        m
    }

    /// Paint one solid colorant over the whole of `b`, the way a content
    /// stream element would, so a test can build a backdrop or a group
    /// interior without going through the interpreter.
    fn paint_all(b: &mut CmykBuffer, c: [Chan; 4], alpha: Chan, blend: Blend) {
        let (w, h) = (b.width, b.height);
        let m = full_mask(w, h);
        b.composite_mask(
            &m,
            (0, 0, w, h),
            c,
            [0.0; crate::compositor::MAX_SPOTS],
            alpha,
            blend,
        );
    }

    /// The one dimension mismatch in this file whose consequence is
    /// SILENT, so it is refused at runtime rather than merely asserted in
    /// debug (`R236` audit, 2026-08-31).
    ///
    /// `into_knockout` replaces the receiver's planes wholesale with clones of
    /// `initial`'s. Every other guard here fails loudly — the compositing
    /// loops index by `y * width + x` and run off the end. This one would not:
    /// longer planes simply shear the image, in release, with no panic.
    ///
    /// It is unreachable through `Canvas`, which binds one `(w, h)` and builds
    /// both buffers from it. Asserted directly because that is the only way to
    /// reach it, and because "unreachable today" is a statement about today's
    /// call sites.
    #[test]
    fn a_knockout_group_refuses_a_backdrop_of_the_wrong_size() {
        let big = CmykBuffer::new(8, 8, CmykIntent::default(), None).unwrap();
        let small = CmykBuffer::new(4, 4, CmykIntent::default(), None).unwrap();

        assert!(
            big.clone().into_knockout(&small).is_none(),
            "a smaller backdrop must be refused, not cloned into place"
        );
        assert!(
            small.clone().into_knockout(&big).is_none(),
            "and a larger one must be too — that is the direction that shears \
             silently rather than panicking"
        );
        // The matching case still works, so the guard is not simply refusing
        // everything, which is how this test would go vacuous.
        let same = CmykBuffer::new(8, 8, CmykIntent::default(), None).unwrap();
        assert!(big.into_knockout(&same).is_some());
    }

    /// THE IDENTITY THE THREE-WAY TEST IN `Canvas::group` RESTS ON.
    ///
    /// `Pass 97.1g` skips the second content walk whenever the group's
    /// interior is backdrop-INdependent (§11.4.4 NOTE 2), on the claim that
    /// isolated and non-isolated composition then agree **exactly**. That
    /// claim is load-bearing and cheap to get wrong, so it is asserted here
    /// rather than trusted: an interior painted entirely with `Normal` must
    /// give the same page whether it was composed in one walk or two.
    ///
    /// If this ever fails, the shortcut in `Canvas::group` is unsound and
    /// the renderer has been silently substituting isolated semantics on
    /// every ordinary group over a non-empty backdrop -- which is exactly
    /// the defect this Pass exists to end, reintroduced through its own
    /// optimisation.
    #[test]
    fn a_normal_only_interior_makes_one_walk_and_two_walks_agree() {
        let intent = CmykIntent::default();
        let backdrop = [0.6, 0.1, 0.0, 0.05];
        let inner = [0.0, 0.7, 0.3, 0.0];

        // --- one walk: the isolated route -------------------------------
        let mut one = CmykBuffer::new(4, 4, intent, None).unwrap();
        paint_all(&mut one, backdrop, 1.0, Blend::Normal);
        let mut iso = one.take_child().unwrap();
        paint_all(&mut iso, inner, 0.5, Blend::Normal);
        one.composite_buffer(&iso, 0.8, Blend::Normal);

        // --- two walks: the non-isolated route ---------------------------
        let mut two = CmykBuffer::new(4, 4, intent, None).unwrap();
        paint_all(&mut two, backdrop, 1.0, Blend::Normal);
        let mut iso2 = two.take_child().unwrap();
        paint_all(&mut iso2, inner, 0.5, Blend::Normal);
        let mut nis = two.child_from_backdrop().unwrap();
        paint_all(&mut nis, inner, 0.5, Blend::Normal);
        two.composite_non_isolated(&iso2, &nis, 0.8, Blend::Normal, None);

        for idx in 0..16 {
            let a = one.pixel(idx);
            let b = two.pixel(idx);
            for ch in 0..4 {
                assert!(
                    (a.c[ch] - b.c[ch]).abs() < 1e-4,
                    "colorant {ch} at {idx}: one-walk {} vs two-walk {}",
                    a.c[ch],
                    b.c[ch]
                );
            }
            assert!(
                (a.a - b.a).abs() < 1e-4,
                "alpha at {idx}: one-walk {} vs two-walk {}",
                a.a,
                b.a
            );
        }
    }

    /// The complementary half, and the reason this pair is two tests
    /// rather than one: the identity above would also hold if
    /// `composite_non_isolated` were quietly doing nothing at all.
    ///
    /// With a backdrop-READING interior -- here `Multiply` inside the
    /// group -- the two routes MUST differ, because that is the entire
    /// content of §11.4.4 NOTE 2. A test that only asserts agreement
    /// cannot tell a correct removal from an absent one (`R162`: could
    /// this ever have come out false?).
    #[test]
    fn a_blending_interior_makes_the_two_routes_differ() {
        let intent = CmykIntent::default();
        let backdrop = [0.6, 0.1, 0.0, 0.05];
        let inner = [0.0, 0.7, 0.3, 0.0];

        let mut one = CmykBuffer::new(2, 2, intent, None).unwrap();
        paint_all(&mut one, backdrop, 1.0, Blend::Normal);
        let mut iso = one.take_child().unwrap();
        paint_all(&mut iso, inner, 1.0, Blend::Multiply);
        one.composite_buffer(&iso, 1.0, Blend::Normal);

        let mut two = CmykBuffer::new(2, 2, intent, None).unwrap();
        paint_all(&mut two, backdrop, 1.0, Blend::Normal);
        let mut iso2 = two.take_child().unwrap();
        paint_all(&mut iso2, inner, 1.0, Blend::Multiply);
        let mut nis = two.child_from_backdrop().unwrap();
        paint_all(&mut nis, inner, 1.0, Blend::Multiply);
        two.composite_non_isolated(&iso2, &nis, 1.0, Blend::Normal, None);

        let a = one.pixel(0);
        let b = two.pixel(0);
        let delta: Chan = (0..4).map(|i| (a.c[i] - b.c[i]).abs()).sum();
        assert!(
            delta > 1e-3,
            "isolated and non-isolated must differ when the interior blends; \
             one-walk {:?} two-walk {:?}",
            a.c,
            b.c
        );
    }

    /// A child seeded from the backdrop carries the backdrop's marks, and
    /// `give_back_child` must clear ALL of them.
    ///
    /// Not a hypothetical: `give_back_child` clears only the dirty
    /// rectangle, so `child_from_backdrop` marking that rectangle is the
    /// only thing standing between the next group and a buffer that starts
    /// with someone else's page in it. A leak here is invisible on a
    /// one-group page and grows with group count, which is the worst shape
    /// a bug can have -- absent from every small reproduction.
    #[test]
    fn a_backdrop_seeded_child_comes_back_clean() {
        let intent = CmykIntent::default();
        let mut b = CmykBuffer::new(4, 4, intent, None).unwrap();
        paint_all(&mut b, [0.9, 0.9, 0.9, 0.9], 1.0, Blend::Normal);
        let seeded = b.child_from_backdrop().unwrap();
        assert!(seeded.pixel(0).a > 0.0, "the seed must actually carry ink");
        b.give_back_child(seeded);
        let next = b.take_child().unwrap();
        for idx in 0..16 {
            let px = next.pixel(idx);
            assert_eq!(px.a, 0.0, "reused child still marked at {idx}");
            assert_eq!(px.c, [0.0; 4], "reused child still inked at {idx}");
        }
    }

    /// `backdrop_present` answers §11.4.5's question -- *is the initial
    /// backdrop transparent?* -- and not the easier one the dirty rectangle
    /// answers, *was anything written?*
    ///
    /// The distinction is the whole reason the helper exists: a buffer
    /// written with fully transparent paint has a dirty rectangle and no
    /// backdrop, and sending it down the two-walk path would be wasted work
    /// on every page whose group sits over blank paper.
    #[test]
    fn a_written_but_transparent_backdrop_is_still_absent() {
        let intent = CmykIntent::default();
        let mut b = CmykBuffer::new(4, 4, intent, None).unwrap();
        assert!(!b.backdrop_present(), "an untouched buffer has no backdrop");
        paint_all(&mut b, [0.5; 4], 0.0, Blend::Normal);
        assert!(
            !b.backdrop_present(),
            "alpha-zero paint leaves the backdrop transparent, whatever the \
             dirty rectangle says"
        );
        paint_all(&mut b, [0.5; 4], 1.0, Blend::Normal);
        assert!(b.backdrop_present(), "opaque paint IS a backdrop");
    }

    #[test]
    fn a_fresh_buffer_is_transparent_and_not_white() {
        let b = CmykBuffer::new(4, 4, CmykIntent::default(), None).unwrap();
        let px = b.pixel(0);
        assert_eq!(px.a, 0.0, "a new buffer must be transparent");
        // The colorants are zero -- which is NO INK -- and that is only
        // safe because alpha is zero too. The assertion is here so that a
        // future change making the buffer opaque-by-default fails loudly
        // rather than silently inverting every luminosity mask.
        assert_eq!(px.c, [0.0; 4]);
    }

    #[test]
    fn the_ceiling_refuses_rather_than_allocating() {
        // One pixel past the ceiling, computed from the constant so the
        // test cannot drift away from the value it is checking.
        let px = DEFAULT_MAX_CMYK_BUFFER_BYTES / BYTES_PER_PIXEL + 1;
        #[allow(clippy::cast_possible_truncation)]
        let w = px as u32;
        assert!(
            CmykBuffer::new(w, 1, CmykIntent::default(), None).is_none(),
            "a buffer past the byte ceiling must be refused, not allocated"
        );
        // ...and the SAME size is permitted once the operator raises the
        // ceiling, which is the whole point of `Pass 132.0`. Deliberately
        // asserted on the refusal path rather than by allocating 256 MiB in
        // a unit test: what is under test is the POLICY arithmetic, and
        // `will_composite_in_cmyk` is the public statement of it.
        // A ceiling of zero refuses everything, including one pixel — a
        // caller passing `Some(0)` gets no ink rather than a panic.
        assert!(CmykBuffer::new(1, 1, CmykIntent::default(), Some(0)).is_none());
        assert!(CmykBuffer::new(0, 10, CmykIntent::default(), None).is_none());
        assert!(CmykBuffer::new(10, 0, CmykIntent::default(), None).is_none());
    }

    #[test]
    fn a_solid_cmyk_paint_survives_with_its_components_intact() {
        // The measurement in the module docs, run forwards: `0 1 0 0`
        // painted into this buffer comes back as `0 1 0 0`, where the sRGB
        // round trip returned `(0, 0.995, 0.409, 0.071)`.
        let mut b = CmykBuffer::new(2, 2, CmykIntent::default(), None).unwrap();
        let m = full_mask(2, 2);
        b.composite_mask(
            &m,
            (0, 0, 2, 2),
            [0.0, 1.0, 0.0, 0.0],
            [0.0; crate::compositor::MAX_SPOTS],
            1.0,
            Blend::Normal,
        );
        assert_eq!(b.pixel(0).c, [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(b.pixel(0).a, 1.0);
    }

    #[test]
    fn coverage_scales_alpha_and_never_the_colorant() {
        // Half coverage of a full-magenta paint must be half-alpha
        // full-magenta, NOT full-alpha half-magenta. Getting this
        // backwards yields edges of the right shape and the wrong colour,
        // and both look plausible.
        let mut b = CmykBuffer::new(1, 1, CmykIntent::default(), None).unwrap();
        let mut m = Mask::new(1, 1).unwrap();
        m.data_mut()[0] = 128;
        b.composite_mask(
            &m,
            (0, 0, 1, 1),
            [0.0, 1.0, 0.0, 0.0],
            [0.0; crate::compositor::MAX_SPOTS],
            1.0,
            Blend::Normal,
        );
        let px = b.pixel(0);
        assert!(
            (px.a - 128.0 / 255.0).abs() < 1e-6,
            "alpha carries coverage"
        );
        assert!(
            (px.c[1] - 1.0).abs() < 1e-6,
            "the colorant is untouched by coverage"
        );
    }

    #[test]
    fn suite_16_2_difference_cell_lands_on_its_surround_through_the_buffer() {
        // The cell this whole Pass was derived from: magenta `0 1 0 0 k`
        // under black `0 0 0 1 k` with `/BM /Difference`. §11.3.4's
        // complement gives `1 - |cb' - cs'|` = `DeviceCMYK 1 0 1 0`, which
        // is the patch's surround colour exactly. Rendered through the
        // sRGB path pdfcer produced `(237, 1, 140)` and pdfium `(202, 29,
        // 108)` -- both blending in RGB, both wrong, differently.
        //
        // The arithmetic itself is pinned by `compositor.rs`'s own test;
        // this one pins that the BUFFER delivers the same answer, which is
        // the claim `Pass 97.1e` actually makes.
        let mut b = CmykBuffer::new(1, 1, CmykIntent::default(), None).unwrap();
        let m = full_mask(1, 1);
        b.composite_mask(
            &m,
            (0, 0, 1, 1),
            [0.0, 0.0, 0.0, 1.0],
            [0.0; crate::compositor::MAX_SPOTS],
            1.0,
            Blend::Normal,
        );
        b.composite_mask(
            &m,
            (0, 0, 1, 1),
            [0.0, 1.0, 0.0, 0.0],
            [0.0; crate::compositor::MAX_SPOTS],
            1.0,
            Blend::Difference,
        );
        let px = b.pixel(0);
        for (got, want) in px.c.iter().zip([1.0, 0.0, 1.0, 0.0].iter()) {
            assert!(
                (got - want).abs() < 1e-5,
                "expected DeviceCMYK 1 0 1 0, got {:?}",
                px.c
            );
        }
    }

    #[test]
    fn the_collapse_converts_before_it_flattens() {
        // The order §11.4.7 requires, checked against the order it is easy
        // to write by accident.
        //
        // Half-alpha rich black, `C = M = Y = K = 0.9` -- the worked
        // example icccer derived the divergence from. Converting first
        // gives `over_white(srgb(0.9,0.9,0.9,0.9))`; flattening first
        // would give `srgb(0.45,0.45,0.45,0.45)`. The two differ because
        // the conversion is a fitted lattice with clamping and does not
        // commute with a linear interpolation.
        //
        // The fixture is deliberately NOT pure K. A first draft used
        // `0 0 0 1` at half alpha and the two orders AGREED to the byte,
        // because the fitted lattice happens to be near-linear along the
        // K axis for the red channel. A test whose two branches coincide
        // proves nothing while looking like it proves everything, which
        // is why the inequality below is asserted rather than assumed.
        let ink = [0.9_f32, 0.9, 0.9, 0.9];
        let mut b = CmykBuffer::new(1, 1, CmykIntent::default(), None).unwrap();
        b.set_pixel(
            0,
            PixelCmyk {
                c: ink,
                s: [0.0; crate::compositor::MAX_SPOTS],
                a: 0.5,
            },
        );
        let out = b.to_srgb_over_white().unwrap();
        let got = out.pixels()[0];

        let ink_srgb = pdfcer_color::color::cmyk_to_srgb_with(
            CmykIntent::default(),
            ink[0],
            ink[1],
            ink[2],
            ink[3],
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let want_r = ((0.5_f32.mul_add(ink_srgb[0], 0.5)).clamp(0.0, 1.0) * 255.0).round() as u8;

        let wrong_order = pdfcer_color::color::cmyk_to_srgb_with(
            CmykIntent::default(),
            ink[0] * 0.5,
            ink[1] * 0.5,
            ink[2] * 0.5,
            ink[3] * 0.5,
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let wrong_r = (wrong_order[0].clamp(0.0, 1.0) * 255.0).round() as u8;

        assert_eq!(
            got.red(),
            want_r,
            "convert-then-flatten is the order 11.4.7 requires"
        );
        assert_ne!(
            want_r, wrong_r,
            "if these ever coincide this test proves nothing and the fixture must change"
        );
        assert_eq!(got.alpha(), 255, "the page is opaque once on the medium");
    }

    #[test]
    fn the_bridge_counts_every_pixel_it_converts() {
        let mut b = CmykBuffer::new(2, 1, CmykIntent::default(), None).unwrap();
        let mut src = Pixmap::new(2, 1).unwrap();
        src.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let changed = b.composite_srgb(&src, (0, 0, 2, 1), 1.0, Blend::Normal);
        assert_eq!(changed, 2);
        assert_eq!(
            b.bridged_pixels(),
            2,
            "every bridged pixel is disclosed, not just the ones that changed"
        );
        // Pure red through max-GCR is `0 1 1 0`.
        let px = b.pixel(0);
        assert!((px.c[0] - 0.0).abs() < 1e-6);
        assert!((px.c[1] - 1.0).abs() < 1e-6);
        assert!((px.c[2] - 1.0).abs() < 1e-6);
    }

    /// THE FIXTURE THE COMPOSITOR RAG WARNS IS THE ONLY KIND THAT CAN
    /// SEE THIS BUG — built with `/ca < 1` on purpose.
    ///
    /// Shape and alpha are equal when opacity is 1, so an all-opaque
    /// knockout test passes under both the correct model and a collapsed
    /// one that uses `α_s` where §11.4.8 says `f_s`. At half opacity they
    /// separate, and a knockout element erases more of what is under it
    /// than an ordinary element does.
    ///
    /// Two half-opacity elements painted over each other: in an ORDINARY
    /// group the second composites over the first and the two accumulate;
    /// in a KNOCKOUT group the second composites against the group's
    /// initial backdrop and the first is knocked out. So the knockout
    /// group's result is the second element alone.
    #[test]
    fn a_knockout_group_knocks_out_by_shape_not_by_alpha() {
        let full = full_mask(1, 1);
        let cyan = [1.0, 0.0, 0.0, 0.0];
        let magenta = [0.0, 1.0, 0.0, 0.0];

        // The ordinary group, for contrast.
        let mut plain = CmykBuffer::new(1, 1, CmykIntent::default(), None).unwrap();
        plain.composite_mask(
            &full,
            (0, 0, 1, 1),
            cyan,
            [0.0; crate::compositor::MAX_SPOTS],
            0.5,
            Blend::Normal,
        );
        plain.composite_mask(
            &full,
            (0, 0, 1, 1),
            magenta,
            [0.0; crate::compositor::MAX_SPOTS],
            0.5,
            Blend::Normal,
        );

        // The knockout group over the same (transparent) backdrop.
        let backdrop = CmykBuffer::new(1, 1, CmykIntent::default(), None).unwrap();
        let mut ko = CmykBuffer::new(1, 1, CmykIntent::default(), None)
            .unwrap()
            .into_knockout(&backdrop)
            .unwrap();
        ko.composite_mask(
            &full,
            (0, 0, 1, 1),
            cyan,
            [0.0; crate::compositor::MAX_SPOTS],
            0.5,
            Blend::Normal,
        );
        ko.composite_mask(
            &full,
            (0, 0, 1, 1),
            magenta,
            [0.0; crate::compositor::MAX_SPOTS],
            0.5,
            Blend::Normal,
        );
        let ko = ko.finish_knockout();

        assert!(
            plain.pixel(0).c[0] > 0.2,
            "the ordinary group keeps the cyan underneath, got {:?}",
            plain.pixel(0).c
        );
        assert!(
            ko.pixel(0).c[0] < 1e-5,
            "the knockout group must have knocked the cyan out entirely, got {:?}",
            ko.pixel(0).c
        );
        assert!(
            (ko.pixel(0).c[1] - 1.0).abs() < 1e-5,
            "…leaving the magenta"
        );
        assert!(
            (ko.pixel(0).a - 0.5).abs() < 1e-5,
            "and the group's own alpha is the last element's, not the union"
        );
    }

    /// A knockout element blends against the group's **initial** backdrop,
    /// never against the elements beneath it.
    ///
    /// Using the accumulator here is the mistake that turns a knockout
    /// group back into a normal one while still looking entirely plausible
    /// on opaque artwork, so it is asserted with a blend mode whose answer
    /// differs between the two backdrops.
    #[test]
    fn a_knockout_element_blends_against_the_initial_backdrop() {
        let full = full_mask(1, 1);
        let mut backdrop = CmykBuffer::new(1, 1, CmykIntent::default(), None).unwrap();
        backdrop.set_pixel(
            0,
            PixelCmyk {
                c: [0.0, 0.0, 0.0, 1.0],
                s: [0.0; crate::compositor::MAX_SPOTS],
                a: 1.0,
            },
        );
        let mut ko = CmykBuffer::new(1, 1, CmykIntent::default(), None)
            .unwrap()
            .into_knockout(&backdrop)
            .unwrap();
        // First element: yellow, which a wrong implementation would then
        // blend the second element against.
        ko.composite_mask(
            &full,
            (0, 0, 1, 1),
            [0.0, 0.0, 1.0, 0.0],
            [0.0; crate::compositor::MAX_SPOTS],
            1.0,
            Blend::Normal,
        );
        // Second: magenta with Difference. Against the INITIAL backdrop
        // (K = 1) §11.3.4 gives `1 − |c_b′ − c_s′|` = `1 0 1 0`, the same
        // answer `compositor.rs`'s own suite test pins.
        ko.composite_mask(
            &full,
            (0, 0, 1, 1),
            [0.0, 1.0, 0.0, 0.0],
            [0.0; crate::compositor::MAX_SPOTS],
            1.0,
            Blend::Difference,
        );
        let out = ko.finish_knockout().pixel(0).c;
        for (got, want) in out.iter().zip([1.0, 0.0, 1.0, 0.0].iter()) {
            assert!(
                (got - want).abs() < 1e-4,
                "blended against the accumulator instead of the initial backdrop: {out:?}"
            );
        }
    }

    /// A non-isolated knockout group's backdrop must be counted **once**.
    ///
    /// The accumulator starts as the backdrop (§11.4.8's `C_0 = C_b`) and
    /// the parent is about to composite the result onto that same backdrop
    /// again, so the result's alpha has to be the group's own `α_g` with
    /// §11.4.4's removal applied. Skipping that is a double-count, and on a
    /// fully covered opaque backdrop it is invisible — hence the partial
    /// alpha here.
    #[test]
    fn a_non_isolated_knockout_group_does_not_count_its_backdrop_twice() {
        let full = full_mask(1, 1);
        let mut backdrop = CmykBuffer::new(1, 1, CmykIntent::default(), None).unwrap();
        backdrop.set_pixel(
            0,
            PixelCmyk {
                c: [0.0, 0.0, 0.0, 1.0],
                s: [0.0; crate::compositor::MAX_SPOTS],
                a: 0.5,
            },
        );
        let mut ko = CmykBuffer::new(1, 1, CmykIntent::default(), None)
            .unwrap()
            .into_knockout(&backdrop)
            .unwrap();
        ko.composite_mask(
            &full,
            (0, 0, 1, 1),
            [1.0, 0.0, 0.0, 0.0],
            [0.0; crate::compositor::MAX_SPOTS],
            0.5,
            Blend::Normal,
        );
        let done = ko.finish_knockout();
        assert!(
            (done.pixel(0).a - 0.5).abs() < 1e-5,
            "the result's alpha is the GROUP's alpha, not the union with its backdrop: {}",
            done.pixel(0).a
        );
    }

    #[test]
    fn a_transparent_source_leaves_the_buffer_alone() {
        let mut b = CmykBuffer::new(1, 1, CmykIntent::default(), None).unwrap();
        b.set_pixel(
            0,
            PixelCmyk {
                c: [0.1, 0.2, 0.3, 0.4],
                s: [0.0; crate::compositor::MAX_SPOTS],
                a: 1.0,
            },
        );
        let before = b.pixel(0);
        let src = Pixmap::new(1, 1).unwrap();
        assert_eq!(b.composite_srgb(&src, (0, 0, 1, 1), 1.0, Blend::Normal), 0);
        assert_eq!(b.pixel(0), before);
    }

    // -----------------------------------------------------------------
    // Spot colorant planes (`Pass 225.0`)
    // -----------------------------------------------------------------

    /// A LUT that renders one flat sRGB colour at every tint above zero,
    /// and white at zero — the shape of a solid ink with no tint ramp.
    ///
    /// Zero must be white regardless of the ink, because §10.8.3 step (b)
    /// samples each separation over a white matte and "no ink" is white
    /// paper. A LUT that returned the ink colour at tint 0 would paint the
    /// whole page.
    fn flat_lut(rgb: [f32; 3]) -> SpotLut {
        SpotLut::build(move |t| if t <= 0.0 { [1.0, 1.0, 1.0] } else { rgb })
    }

    /// Would catch: a second paint in the same colorant allocating a second
    /// plane, which would double the page's memory and — worse — split one
    /// ink across two planes so the collapse multiplied it in twice.
    #[test]
    fn one_colorant_gets_exactly_one_plane_however_often_it_is_named() {
        let mut b = CmykBuffer::new(4, 4, CmykIntent::Calibrated, None).unwrap();
        let first = b.spot_index(b"PANTONE 265 C", || flat_lut([0.5, 0.2, 0.8]));
        let again = b.spot_index(b"PANTONE 265 C", || flat_lut([0.0, 0.0, 0.0]));
        assert_eq!(first, Some(0));
        assert_eq!(again, Some(0), "the same name must reuse its plane");
        assert_eq!(b.spot_plane_count(), 1);
        assert_eq!(b.spots_flattened(), 0);
    }

    /// Would catch: colorant identity being compared as a lossy string.
    ///
    /// These two names are DIFFERENT byte strings that both decode to the
    /// same `String` under `from_utf8_lossy`, because every invalid
    /// sequence maps to one `U+FFFD`. §7.3.5 NOTE 4 makes them distinct
    /// names even if they rendered identically, and if they shared a plane
    /// two inks would silently composite as one colour.
    #[test]
    fn byte_differing_colorant_names_are_distinct_inks() {
        let mut b = CmykBuffer::new(4, 4, CmykIntent::Calibrated, None).unwrap();
        let a = b.spot_index(b"ink\xC3\x28", || flat_lut([1.0, 0.0, 0.0]));
        let c = b.spot_index(b"ink\xA0\xA1", || flat_lut([0.0, 1.0, 0.0]));
        assert_eq!(a, Some(0));
        assert_eq!(c, Some(1), "lossy-equal names must NOT share a plane");
        assert_eq!(b.spot_colorant(0).unwrap(), b"ink\xC3\x28");
        assert_eq!(b.spot_colorant(1).unwrap(), b"ink\xA0\xA1");
    }

    /// Would catch: the roster growing past `MAX_SPOTS`, or the overflow
    /// being dropped silently instead of counted.
    ///
    /// Sabotage note: removing the `spots_flattened` increment leaves the
    /// plane count assertion passing — the counter is the only thing that
    /// distinguishes "refused and disclosed" from "refused".
    #[test]
    fn the_roster_caps_and_the_surplus_is_counted_once_per_colorant() {
        let mut b = CmykBuffer::new(4, 4, CmykIntent::Calibrated, None).unwrap();
        for i in 0..crate::compositor::MAX_SPOTS {
            let name = format!("ink{i}");
            assert_eq!(
                b.spot_index(name.as_bytes(), || flat_lut([0.5, 0.5, 0.5])),
                Some(i)
            );
        }
        assert_eq!(b.spot_plane_count(), crate::compositor::MAX_SPOTS);
        assert_eq!(b.spots_flattened(), 0, "nothing refused yet");

        assert_eq!(b.spot_index(b"one-too-many", || flat_lut([0.0; 3])), None);
        assert_eq!(b.spots_flattened(), 1);
        // A second paint in the SAME refused colorant is the same fact, not
        // a new one -- the counter answers "how many inks lost their
        // identity", not "how many fills happened".
        assert_eq!(b.spot_index(b"one-too-many", || flat_lut([0.0; 3])), None);
        assert_eq!(b.spots_flattened(), 1, "one ink, however many fills");
        assert_eq!(b.spot_index(b"another", || flat_lut([0.0; 3])), None);
        assert_eq!(b.spots_flattened(), 2, "a second ink is a second fact");
    }

    /// Would catch: a reused child carrying one group's counters into the
    /// next, so the page total counts the first group twice.
    #[test]
    fn a_reused_child_does_not_carry_counters_into_the_next_group() {
        let mut page = CmykBuffer::new(4, 4, CmykIntent::Calibrated, None).unwrap();
        let mut first = page.take_child().unwrap();
        note_flattened(&mut first, b"lost ink", SpotRefusal::Roster);
        first.native_images_pixels = 7;
        page.absorb_counters(&first);
        page.give_back_child(first);

        let second = page.take_child().unwrap();
        assert_eq!(second.spots_flattened(), 0);
        assert_eq!(second.native_image_pixels(), 0);
        page.absorb_counters(&second);
        assert_eq!(page.spots_flattened(), 1);
        assert_eq!(page.native_image_pixels(), 7);
    }

    /// Would catch: a plane being allocated past the buffer's own memory
    /// ceiling, which is the single measurement that set `MAX_SPOTS` to 4.
    #[test]
    fn a_plane_that_would_cross_the_ceiling_is_refused_not_allocated() {
        // Exactly enough for the five mandatory planes and no more.
        let n = 64 * 64;
        let ceiling = n * BYTES_PER_PIXEL;
        let mut b = CmykBuffer::new(64, 64, CmykIntent::Calibrated, Some(ceiling)).unwrap();
        assert_eq!(b.spot_index(b"Suite Green", || flat_lut([0.0; 3])), None);
        assert_eq!(b.spot_plane_count(), 0);
        assert_eq!(b.spots_flattened(), 1);

        // One plane's worth of headroom, and it fits.
        let roomier = ceiling + n * core::mem::size_of::<Chan>();
        let mut b2 = CmykBuffer::new(64, 64, CmykIntent::Calibrated, Some(roomier)).unwrap();
        assert_eq!(
            b2.spot_index(b"Suite Green", || flat_lut([0.0; 3])),
            Some(0)
        );
        assert_eq!(b2.spots_flattened(), 0);
    }

    /// Would catch: a lazily-created plane not reading back as zero for
    /// pixels painted before it existed.
    ///
    /// This is the property the whole no-pre-pass design rests on. If a
    /// plane created mid-page were anything but zero where nothing painted
    /// it, every mark laid down before the document first named that
    /// colorant would acquire ink it never had.
    #[test]
    fn a_plane_created_mid_page_is_no_ink_everywhere_behind_it() {
        let mut b = CmykBuffer::new(2, 2, CmykIntent::Calibrated, None).unwrap();
        paint_all(&mut b, [0.0, 0.0, 0.0, 1.0], 1.0, Blend::Normal);
        assert!(b.pixel(0).s.iter().all(|t| *t == 0.0));

        assert_eq!(b.spot_index(b"late", || flat_lut([0.2, 0.4, 0.6])), Some(0));
        for idx in 0..4 {
            assert_eq!(
                b.pixel(idx).s[0],
                0.0,
                "a colorant the page had not named yet has no ink anywhere"
            );
        }
    }

    /// Would catch: the collapse painting a spot colorant that has no ink,
    /// which would tint the whole page.
    ///
    /// **The LUT here is DELIBERATELY MALFORMED: it returns solid red at
    /// tint zero.** A well-behaved tint transform gives white for "no ink",
    /// and a test built on one cannot fail -- multiplying by white is the
    /// identity whether or not the zero-tint early-out exists. That was
    /// established by sabotage: disabling the early-out left the
    /// well-behaved version of this test green.
    ///
    /// But a tint transform is an arbitrary PDF function (§7.10) supplied
    /// by the document, and nothing obliges it to be sane at zero. A
    /// `Separation` whose transform returns ink at tint 0 would, without
    /// the early-out, tint EVERY PIXEL OF THE PAGE the moment its plane was
    /// allocated -- including the whole area it never painted.
    ///
    /// So the hostile LUT is the point, not a curiosity: it makes the
    /// early-out load-bearing and therefore testable, and it pins a
    /// robustness property against untrusted input rather than a
    /// performance one.
    #[test]
    fn an_empty_spot_plane_changes_no_pixel() {
        let mut plain = CmykBuffer::new(3, 3, CmykIntent::Calibrated, None).unwrap();
        paint_all(&mut plain, [0.4, 0.1, 0.0, 0.2], 1.0, Blend::Normal);
        let before = plain.to_srgb_over_white().unwrap();

        let mut with_plane = CmykBuffer::new(3, 3, CmykIntent::Calibrated, None).unwrap();
        paint_all(&mut with_plane, [0.4, 0.1, 0.0, 0.2], 1.0, Blend::Normal);
        // Solid red at EVERY tint, including zero -- see the doc above.
        assert_eq!(
            with_plane.spot_index(b"unused", || SpotLut::build(|_| [1.0, 0.0, 0.0])),
            Some(0)
        );
        let after = with_plane.to_srgb_over_white().unwrap();

        assert_eq!(
            before.data(),
            after.data(),
            "an allocated but unpainted plane must be the identity"
        );
    }

    /// Would catch: the collapse being additive, or replacing the process
    /// colour rather than multiplying into it (§10.8.3 step (c)).
    ///
    /// A pure-green ink `[0,1,0]` over a page whose process colour is white
    /// must give green; over a page that is already fully black it must
    /// stay black, because multiply cannot lighten.
    #[test]
    fn the_spot_fold_is_a_multiply_not_a_replacement() {
        let mut white = CmykBuffer::new(1, 1, CmykIntent::Calibrated, None).unwrap();
        paint_all(&mut white, [0.0, 0.0, 0.0, 0.0], 1.0, Blend::Normal);
        white
            .spot_index(b"green", || flat_lut([0.0, 1.0, 0.0]))
            .unwrap();
        white.set_pixel(
            0,
            PixelCmyk {
                c: [0.0; 4],
                s: {
                    let mut s = [0.0; crate::compositor::MAX_SPOTS];
                    s[0] = 1.0;
                    s
                },
                a: 1.0,
            },
        );
        let px = white.to_srgb_over_white().unwrap();
        let got = px.pixel(0, 0).unwrap();
        assert_eq!(
            (got.red(), got.green(), got.blue()),
            (0, 255, 0),
            "solid green ink on white paper is green"
        );

        let mut black = CmykBuffer::new(1, 1, CmykIntent::Calibrated, None).unwrap();
        black
            .spot_index(b"green", || flat_lut([0.0, 1.0, 0.0]))
            .unwrap();
        black.set_pixel(
            0,
            PixelCmyk {
                c: [0.0, 0.0, 0.0, 1.0],
                s: {
                    let mut s = [0.0; crate::compositor::MAX_SPOTS];
                    s[0] = 1.0;
                    s
                },
                a: 1.0,
            },
        );
        let px2 = black.to_srgb_over_white().unwrap();
        let got2 = px2.pixel(0, 0).unwrap();
        assert!(
            got2.red() < 40 && got2.green() < 40 && got2.blue() < 40,
            "multiply cannot lighten: green over solid black stays dark, got {:?}",
            (got2.red(), got2.green(), got2.blue())
        );
    }

    /// Would catch: the LUT not being interpolated, or its endpoints being
    /// off by one entry — the two tints real artwork uses most.
    #[test]
    fn the_lut_hits_both_endpoints_exactly_and_interpolates_between() {
        let lut = SpotLut::build(|t| [t, 1.0 - t, 0.5]);
        assert_eq!(lut.at(0.0), [0.0, 1.0, 0.5]);
        assert_eq!(lut.at(1.0), [1.0, 0.0, 0.5]);
        let mid = lut.at(0.5);
        assert!((mid[0] - 0.5).abs() < 1e-3, "{mid:?}");
        assert!((mid[1] - 0.5).abs() < 1e-3, "{mid:?}");
        // Out of range is clamped, never indexed out of bounds.
        assert_eq!(lut.at(-1.0), [0.0, 1.0, 0.5]);
        assert_eq!(lut.at(2.0), [1.0, 0.0, 0.5]);
    }

    /// Would catch: an unrenderable colorant defaulting to black, which
    /// would paint a solid rectangle over correct content.
    #[test]
    fn an_undeterminable_colorant_is_the_identity_not_black() {
        let lut = SpotLut::transparent();
        for t in [0.0, 0.25, 1.0] {
            assert_eq!(lut.at(t), [1.0, 1.0, 1.0]);
        }
    }

    /// Would catch: a NON-SEPARABLE blend mode being applied to a spot
    /// plane, which §11.7.4.2 forbids with a `shall`.
    ///
    /// `Blend::apply_subtractive`'s non-separable arm complements exactly
    /// three channels and hands them to a CIE hue/saturation/luminosity
    /// computation. There is no meaning to the "hue" of a single ink plane,
    /// so the arm is structurally CMYK-only — the spot planes must fall
    /// back to `Normal`, i.e. take the source tint outright.
    ///
    /// **SABOTAGE-SURVIVING, DELIBERATELY, AND SAID SO.** Deleting
    /// `blend_spots`'s `NonSeparable` guard leaves this test green, because
    /// `blend_separable`'s own final arm already answers `cs` for a
    /// non-separable mode — the same value `Normal` gives. The contract has
    /// **two** enforcers and this test cannot tell them apart.
    ///
    /// That is recorded rather than repaired. The test asserts the
    /// observable contract, which is the thing worth pinning; a test
    /// rewritten to detect *which* mechanism ran would be asserting an
    /// implementation detail that either mechanism is entitled to change.
    /// What must not happen is a future reader taking a green run here as
    /// proof that the guard is load-bearing — see `blend_spots`' docs.
    #[test]
    fn a_non_separable_blend_degrades_to_normal_on_spot_planes() {
        use pdfcer_ink::nonsep::NonSeparableBlend;
        let backdrop = PixelCmyk {
            c: [0.1, 0.2, 0.3, 0.4],
            s: [0.9, 0.0, 0.0, 0.0],
            a: 1.0,
        };
        let source = PixelCmyk {
            c: [0.5, 0.5, 0.5, 0.5],
            s: [0.25, 0.0, 0.0, 0.0],
            a: 1.0,
        };
        let out = crate::compositor::composite_element_cmyk(
            backdrop,
            source,
            Blend::NonSeparable(NonSeparableBlend::Luminosity),
        );
        assert!(
            (out.s[0] - 0.25).abs() < 1e-6,
            "the source tint must pass through untouched, got {}",
            out.s[0]
        );
    }

    /// Would catch: a SEPARABLE blend mode being skipped on spot planes,
    /// which would make a `Multiply` over a spot backdrop behave as
    /// `Normal` and quietly lose the backdrop's ink.
    #[test]
    fn a_separable_blend_does_reach_the_spot_planes() {
        let backdrop = PixelCmyk {
            c: [0.0; 4],
            s: [0.5, 0.0, 0.0, 0.0],
            a: 1.0,
        };
        let source = PixelCmyk {
            c: [0.0; 4],
            s: [0.5, 0.0, 0.0, 0.0],
            a: 1.0,
        };
        let out = crate::compositor::composite_element_cmyk(backdrop, source, Blend::Multiply);
        // Multiply in the additive sense on ink coverage 0.5 over 0.5:
        // 1 - (1-0.5)*(1-0.5) = 0.75.
        assert!(
            (out.s[0] - 0.75).abs() < 1e-6,
            "expected 0.75 from Multiply on two half tints, got {}",
            out.s[0]
        );
    }

    /// Would catch: [`CmykBuffer::composite_overprint`] failing to PAINT a
    /// spot colorant the source names — the gap `Pass 229.0` closed.
    ///
    /// ## Why this test exists rather than a suite measurement
    ///
    /// The conformance corpus does not exercise it. Probed on the patch
    /// this work targets: `composite_overprint` runs 29 times and **every
    /// one has zero spot inks** — that patch's spot fill is not
    /// overprinting, so it reaches the ordinary paint path instead. Code
    /// that a suite cannot reach is code a suite cannot verify, and
    /// shipping it on "the numbers did not move" would be shipping it
    /// untested.
    ///
    /// Before `Pass 229.0` a spot colorant under overprint could only be
    /// PRESERVED, never painted: Table 149 puts every component of a
    /// spot-only source in the *not named in source space* column, which
    /// under `OP true` is the backdrop, so the paint marked nothing in the
    /// four process planes and the mark was simply absent. The refusal that
    /// documented this said *"the real fix is the per-colorant buffer,
    /// filed and not reachable from here"* — this is that fix arriving.
    #[test]
    fn overprint_paints_a_spot_the_source_names_and_preserves_one_it_does_not() {
        use pdfcer_ink::overprint::ComponentRule;
        let mut b = CmykBuffer::new(1, 1, CmykIntent::Calibrated, None).unwrap();
        let named = b
            .spot_index(b"named", || flat_lut([0.0, 1.0, 0.0]))
            .unwrap();
        let other = b
            .spot_index(b"other", || flat_lut([1.0, 0.0, 0.0]))
            .unwrap();
        // A backdrop carrying BOTH inks, so "preserved" and "painted" are
        // distinguishable rather than both reading as "unchanged".
        let mut backdrop = [0.0; crate::compositor::MAX_SPOTS];
        backdrop[named] = 0.25;
        backdrop[other] = 0.75;
        b.set_pixel(
            0,
            PixelCmyk {
                c: [0.0, 0.0, 0.0, 0.2],
                s: backdrop,
                a: 1.0,
            },
        );

        let mut spots: [Option<Chan>; crate::compositor::MAX_SPOTS] =
            [None; crate::compositor::MAX_SPOTS];
        spots[named] = Some(1.0);
        b.composite_overprint(
            &full_mask(1, 1),
            (0, 0, 1, 1),
            // Every process channel left to the backdrop, which is what a
            // spot-only source's Table 149 row says.
            [ComponentRule::Backdrop; 4],
            [0.0; 4],
            spots,
            1.0,
        );

        let after = b.pixel(0);
        assert!(
            (after.s[named] - 1.0).abs() < 1e-6,
            "the NAMED colorant must be painted, got {}",
            after.s[named]
        );
        assert!(
            (after.s[other] - 0.75).abs() < 1e-6,
            "the colorant the source does not name must be left to the backdrop -- Table 149's whole rule, got {}",
            after.s[other]
        );
        assert!(
            (after.c[3] - 0.2).abs() < 1e-6,
            "and every process channel this source left to the backdrop is untouched, got {:?}",
            after.c
        );
    }

    /// Would catch: the overprint path ignoring coverage and alpha on the
    /// spot planes while honouring them on the process ones — a spot edge
    /// that is hard where every other edge in the renderer is soft.
    #[test]
    fn a_spot_painted_under_overprint_honours_partial_alpha() {
        use pdfcer_ink::overprint::ComponentRule;
        let mut b = CmykBuffer::new(1, 1, CmykIntent::Calibrated, None).unwrap();
        let plane = b.spot_index(b"ink", || flat_lut([0.0, 0.0, 1.0])).unwrap();
        b.set_pixel(
            0,
            PixelCmyk {
                c: [0.0; 4],
                s: [0.0; crate::compositor::MAX_SPOTS],
                a: 1.0,
            },
        );
        let mut spots: [Option<Chan>; crate::compositor::MAX_SPOTS] =
            [None; crate::compositor::MAX_SPOTS];
        spots[plane] = Some(1.0);
        b.composite_overprint(
            &full_mask(1, 1),
            (0, 0, 1, 1),
            [ComponentRule::Backdrop; 4],
            [0.0; 4],
            spots,
            0.5,
        );
        assert!(
            (b.pixel(0).s[plane] - 0.5).abs() < 1e-6,
            "half alpha over no ink must land half the tint, got {}",
            b.pixel(0).s[plane]
        );
    }

    /// ISO 32000-1 §11.3.3: a half-covered overprinting paint over nothing
    /// lands half its ink once, not a quarter. Both overprint routes.
    #[test]
    fn partial_coverage_overprint_over_nothing_lands_its_ink_once() {
        use pdfcer_ink::overprint::ComponentRule;
        let rules = [
            ComponentRule::Backdrop,
            ComponentRule::Backdrop,
            ComponentRule::Backdrop,
            ComponentRule::Source,
        ];
        let mut half = full_mask(1, 1);
        half.data_mut()[0] = 128;
        let mut b = CmykBuffer::new(1, 1, CmykIntent::Calibrated, None).unwrap();
        b.composite_overprint(
            &half,
            (0, 0, 1, 1),
            rules,
            [0.0, 0.0, 0.0, 1.0],
            [None; crate::compositor::MAX_SPOTS],
            1.0,
        );
        let mut v = CmykBuffer::new(1, 1, CmykIntent::Calibrated, None).unwrap();
        v.composite_overprint_varying((0, 0, 1, 1), rules, 1.0, |_, _| {
            Some(([0.0, 0.0, 0.0, 1.0], 0.5))
        });
        for (route, px) in [("mask", b.pixel(0)), ("varying", v.pixel(0))] {
            let (ink, _) = px.landed();
            assert!((ink[3] - 0.5).abs() < 0.01, "{route}: {ink:?}");
        }
    }
}
