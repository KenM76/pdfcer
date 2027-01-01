//! Work ceilings shared by every content stream that one render runs.
//!
//! The per-stream guards (the depth limit and the cycle set) stop unbounded
//! recursion, but they do not stop fan-out. Eight distinct forms that each
//! draw the next one twice are 2^8 paints, and a Type 3 glyph that shows
//! eight of its own glyphs is 8^64 paints, at every depth the limit allows.
//! A budget counted across the whole render bounds that, and a coverage
//! ceiling bounds the pixels painted by streams that do not nest at all.
//! Past the coverage ceiling paints are drawn at reduced fidelity up to a
//! hard ceiling ([`REDUCED_COVERAGE_FACTOR`]); past that or the nesting
//! budget, the remaining content is left out and
//! [`crate::interpret::Diagnostics::content_truncated`] counts each stream
//! or paint that was skipped (ARCHITECTURE.md §10.1).

use std::cell::Cell;

/// A count of nested content streams per render that an operator may
/// choose for [`crate::RenderLimits::max_nested_paints`]. The default sets
/// no count: [`MAX_NESTED_WORK`] bounds the same fan-out by the time it
/// costs.
pub const MAX_NESTED_PAINTS: usize = 50_000;

/// The work, in [`NESTED_STREAM_WORK`] units, that content streams at
/// depth 2 or below may spend in one render. A depth-2 stream is one invoked
/// from inside a form XObject, a Type 3 glyph procedure, a pattern cell or a
/// soft mask.
///
/// Depths 0 and 1 are free: the page's own content, and the forms or Type 3
/// glyphs it invokes directly. That keeps a long document set entirely in a
/// Type 3 font inside the budget however many glyphs it shows.
///
/// Time: 2^30 units is about 25 s of the cheapest nested streams on the
/// calibration machine (an optimised build, about 90 us per stream).
pub const MAX_NESTED_WORK: u64 = 1 << 30;

/// The work one nested stream costs on entry, in units of one byte of
/// decoded content (tokens included): running a stream costs about as much
/// as decoding 4096 bytes of it, whatever its length.
pub const NESTED_STREAM_WORK: u64 = 4096;

/// The bytes of decoded content that all streams one render is executing
/// may hold at once: the page's content plus every form, pattern cell and
/// glyph procedure further up the stack. Both the decoded buffer and the
/// token list count. A finished stream gives its bytes back.
pub const MAX_PAGE_CONTENT: usize = 512 << 20;

/// How many canvases' worth of device pixels one render may paint, counted
/// as the area each fill, stroke, shading and image can reach on the
/// canvas. The ceiling is this many canvases or [`MIN_COVERAGE`], whichever
/// is larger, so a small canvas still allows thousands of full-page fills.
pub const COVERAGE_PER_CANVAS: u64 = 256;

/// The smallest coverage ceiling, in device pixels, whatever the canvas
/// size. About four seconds of full-canvas fills.
pub const MIN_COVERAGE: u64 = 1 << 33;

/// How many pixels of the ceiling one pixel of a translucent or blended
/// paint costs: a fill, stroke, `sh` or image under a constant alpha below
/// 1 or a blend mode other than `Normal`. Measured: a half-alpha full-page
/// fill costs about 14 times an opaque one per pixel, so without the weight
/// the ceiling allowed about 40 seconds of them.
pub const BLENDED_PAINT_WEIGHT: u64 = 16;

/// How many pixels of the ceiling one pixel of mesh work costs (shading
/// types 4 to 7). Each triangle is charged the pixels of its device
/// bounds that land in the paint area, plus [`MESH_TRIANGLE_COST`]; each
/// patch is charged its subdivision grid points before they are evaluated.
/// Measured: a mesh triangle costs about 14 ns per pixel of its bounds,
/// against about 0.3 ns for an opaque fill, so overlapping triangles spend
/// the ceiling at the same rate in seconds as opaque fills do.
pub const MESH_PIXEL_WEIGHT: u64 = 48;

/// The pixels of mesh work one triangle costs before it reaches a pixel:
/// its setup, and the whole cost of a triangle outside the paint area.
pub const MESH_TRIANGLE_COST: u64 = 16;

/// How many times the coverage ceiling paths, glyphs, shadings and images
/// may paint in all. Past the ceiling and up to this multiple of it, each
/// one is drawn without edge anti-aliasing and counted in
/// [`crate::interpret::Diagnostics::content_approximated`]; only past this
/// hard ceiling is the rest left out. Mesh work and soft-mask buffers have
/// no cheaper drawing and stop at the ceiling itself. Measured: dropping
/// anti-aliasing makes a wide curved stroke about 4.6 times cheaper but a
/// rectangle fill no cheaper (its cost is compositing), so a fill-only page
/// takes up to this many times as long as the ceiling alone allows. Four
/// lets a page of 20,000 full-page fills finish at 1008 x 1008 pixels;
/// measured worst case of a fill-only page, release: 8.5 s at 1008 x 1008,
/// 23 s at 3000 x 3000.
pub const REDUCED_COVERAGE_FACTOR: u64 = 4;

/// How [`PageBudget::cover_tiered`] lets a paint through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fidelity {
    /// Within the coverage ceiling.
    Full,
    /// Past the ceiling, within [`REDUCED_COVERAGE_FACTOR`] times it.
    Reduced,
}

/// The coverage ceiling for a canvas at `per_canvas` coverage, the floor
/// scaled with it; `None` is unlimited.
fn coverage_limit(canvas_pixels: u64, per_canvas: Option<u64>) -> u64 {
    let Some(c) = per_canvas else {
        return u64::MAX;
    };
    let floor = (MIN_COVERAGE / COVERAGE_PER_CANVAS).saturating_mul(c);
    canvas_pixels.saturating_mul(c).max(floor)
}

/// Why [`PageBudget::enter`] refused a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// [`crate::RenderLimits::max_nested_paints`] is spent.
    Paints,
    /// [`crate::RenderLimits::max_nested_work`] is spent.
    Work,
    /// Holding this stream would pass [`MAX_PAGE_CONTENT`].
    Content,
    /// The page has painted past its coverage ceiling ([`COVERAGE_PER_CANVAS`]).
    Coverage,
}

impl Refusal {
    /// The diagnostic note for this refusal.
    pub(crate) const fn note(self) -> &'static [u8] {
        match self {
            Self::Paints => b"ContentTruncated(nested paints past max_nested_paints)",
            Self::Work => b"ContentTruncated(nested work past max_nested_work)",
            Self::Content => b"ContentTruncated(decoded content held past MAX_PAGE_CONTENT)",
            Self::Coverage => b"ContentTruncated(painted area past COVERAGE_PER_CANVAS)",
        }
    }

    /// The render limit behind this refusal.
    pub(crate) const fn limit(self) -> crate::limits_reached::Limit {
        use crate::limits_reached::Limit;
        match self {
            Self::Paints => Limit::NestedPaints,
            Self::Work => Limit::NestedWork,
            Self::Content => Limit::PageContent,
            Self::Coverage => Limit::Coverage,
        }
    }
}

/// The note for a paint left out past the hard ceiling.
pub(crate) const HARD_COVERAGE_NOTE: &[u8] =
    b"ContentTruncated(painted area past REDUCED_COVERAGE_FACTOR x COVERAGE_PER_CANVAS)";

/// The note for a paint drawn at reduced fidelity past the ceiling.
pub(crate) const REDUCED_COVERAGE_NOTE: &[u8] =
    b"ContentApproximated(painted area past COVERAGE_PER_CANVAS, drawn without anti-aliasing)";

/// One render's running totals. Created once, as a local of each root entry
/// point's frame (see [`Self::nesting_room`]), and borrowed by every nested
/// interpreter.
#[derive(Debug, Default)]
pub(crate) struct PageBudget {
    nested_paints: Cell<usize>,
    nested_work: Cell<u64>,
    held: Cell<usize>,
    nested: Cell<u64>,
    coverage: Cell<u64>,
    mesh_cuts: Cell<usize>,
    mesh_coarse: Cell<usize>,
    mesh_reduced: Cell<usize>,
    /// Soft masks built so far, shared by every nested interpreter.
    pub(crate) masks: crate::mask_memo::MaskMemo,
    /// Image XObjects decoded and reduced so far, shared the same way.
    pub(crate) images: crate::image_memo::ImageMemo,
    /// Tiling-pattern cells rendered so far, shared the same way.
    pub(crate) tiles: crate::tile_memo::TileMemo,
    /// Transparency-group forms rendered so far, shared the same way.
    pub(crate) forms: crate::form_memo::FormMemo,
    /// Type 1 shading function work spent so far, shared the same way.
    pub(crate) functions: crate::shading::function_based::FunctionWork,
    limits: crate::RenderLimits,
}

/// Charges one mesh paint's triangles and patches against a
/// [`PageBudget`]'s coverage ceiling, weighted by [`MESH_PIXEL_WEIGHT`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct MeshMeter<'a> {
    budget: &'a PageBudget,
    canvas_pixels: u64,
}

impl<'a> MeshMeter<'a> {
    /// The render's type 1 shading function work.
    pub(crate) fn functions(&self) -> &'a crate::shading::function_based::FunctionWork {
        &self.budget.functions
    }

    /// Count this paint's patch mesh as subdivided coarser than asked.
    pub(crate) fn coarsened(&self) {
        let n = &self.budget.mesh_coarse;
        n.set(n.get() + 1);
    }

    /// Count this paint's mesh as scanned below device resolution.
    pub(crate) fn reduced(&self) {
        let n = &self.budget.mesh_reduced;
        n.set(n.get() + 1);
    }

    /// The weighted coverage left under the ceiling.
    pub(crate) fn left(&self) -> u64 {
        self.budget
            .coverage_limit(self.canvas_pixels)
            .saturating_sub(self.budget.coverage.get())
    }

    /// A meter for a paint onto a canvas of `canvas_pixels`.
    pub(crate) const fn new(budget: &'a PageBudget, canvas_pixels: u64) -> Self {
        Self {
            budget,
            canvas_pixels,
        }
    }

    /// Charge `pixels` of mesh work. Returns `false` once the ceiling is
    /// spent, and counts the paint in [`PageBudget::mesh_cuts`]; the caller
    /// stops the mesh there.
    pub(crate) fn charge(&self, pixels: u64) -> bool {
        let weighted = pixels.saturating_mul(MESH_PIXEL_WEIGHT);
        if self.budget.cover(weighted, self.canvas_pixels) {
            return true;
        }
        let cuts = &self.budget.mesh_cuts;
        cuts.set(cuts.get() + 1);
        false
    }
}

impl PageBudget {
    /// A budget under `limits` rather than the default ceilings.
    pub(crate) fn with_limits(limits: crate::RenderLimits) -> Self {
        Self {
            functions: crate::shading::function_based::FunctionWork::capped(
                limits.max_function_work,
            ),
            limits,
            ..Self::default()
        }
    }

    /// Whether the stack has room for another nested content stream. The
    /// budget lives in the render's root frame, so its address is where the
    /// render's stack began ([`crate::stack_room`]).
    pub(crate) fn nesting_room(&self) -> bool {
        let root = std::ptr::from_ref(self).addr();
        crate::stack_room::has_room(crate::stack_room::stack_address().abs_diff(root))
    }

    /// Hold `bytes` of rasters a nested content stream pins while it runs,
    /// against `memory` (the render's [`crate::RenderOptions::decode_limits`]
    /// budget) for every nested stream open at once. `None`, holding
    /// nothing, when they would pass it.
    pub(crate) fn hold_nested(&self, bytes: u64, memory: u64) -> Option<NestedHold<'_>> {
        let total = self.nested.get().saturating_add(bytes);
        (total <= memory).then(|| {
            self.nested.set(total);
            NestedHold {
                budget: self,
                bytes,
            }
        })
    }

    fn coverage_limit(&self, canvas_pixels: u64) -> u64 {
        coverage_limit(canvas_pixels, self.limits.max_coverage)
    }

    /// Why a stream at `depth` would be refused before its content is
    /// held, if it would. The callers ask before decoding, so a spent budget
    /// skips the inflate and the parse as well as the run.
    pub(crate) fn nested_spent(&self, depth: usize) -> Option<Refusal> {
        if depth < 2 {
            return None;
        }
        let paints = self.limits.max_nested_paints.unwrap_or(u64::MAX);
        let work = self.limits.max_nested_work.unwrap_or(u64::MAX);
        if self.nested_paints.get() as u64 >= paints {
            Some(Refusal::Paints)
        } else if self.nested_work.get() >= work {
            Some(Refusal::Work)
        } else {
            None
        }
    }

    /// Nested content streams run so far.
    pub(crate) fn nested_paints(&self) -> usize {
        self.nested_paints.get()
    }

    /// Charge one stream at XObject nesting `depth` that holds `bytes` of
    /// decoded content. The bytes stay charged until the returned guard
    /// drops.
    ///
    /// # Errors
    ///
    /// A [`Refusal`] if the stream would pass either ceiling. Nothing is
    /// charged when it is refused.
    pub(crate) fn enter(&self, depth: usize, bytes: usize) -> Result<Held<'_>, Refusal> {
        if let Some(why) = self.nested_spent(depth) {
            return Err(why);
        }
        let held = self.hold(bytes)?;
        if depth >= 2 {
            self.nested_paints.set(self.nested_paints.get() + 1);
            self.spend(NESTED_STREAM_WORK.saturating_add(bytes as u64));
        }
        Ok(held)
    }

    /// Charge a later window of `bytes` of a stream at `depth` already
    /// entered, as [`Self::enter`] charges its first.
    ///
    /// # Errors
    ///
    /// The [`Refusal`] that leaves the window out, charging nothing.
    pub(crate) fn enter_window(&self, depth: usize, bytes: usize) -> Result<Held<'_>, Refusal> {
        if depth >= 2
            && self
                .limits
                .max_nested_work
                .is_some_and(|w| self.nested_work.get() >= w)
        {
            return Err(Refusal::Work);
        }
        let held = self.hold(bytes)?;
        if depth >= 2 {
            self.spend(bytes as u64);
        }
        Ok(held)
    }

    fn spend(&self, work: u64) {
        self.nested_work
            .set(self.nested_work.get().saturating_add(work));
    }
}

impl PageBudget {
    /// Charge `bytes` of decoded content against [`MAX_PAGE_CONTENT`]
    /// alone.
    ///
    /// # Errors
    ///
    /// [`Refusal::Content`], charging nothing.
    pub(crate) fn hold(&self, bytes: usize) -> Result<Held<'_>, Refusal> {
        let held = self.held.get().saturating_add(bytes);
        if held as u64 > self.limits.max_page_content.unwrap_or(u64::MAX) {
            return Err(Refusal::Content);
        }
        self.held.set(held);
        Ok(Held {
            budget: self,
            bytes,
        })
    }

    /// Charge a paint reaching `pixels` device pixels on a canvas of
    /// `canvas_pixels`. Returns `false`, charging nothing, once the
    /// render's coverage ceiling is spent; every later paint is refused
    /// too, so the rest of the page is left out rather than holes.
    pub(crate) fn cover(&self, pixels: u64, canvas_pixels: u64) -> bool {
        self.charge_within(pixels, self.coverage_limit(canvas_pixels))
    }

    /// [`Self::cover`] for a paint with a reduced-fidelity drawing: `None`
    /// once [`REDUCED_COVERAGE_FACTOR`] times the ceiling is spent.
    pub(crate) fn cover_tiered(&self, pixels: u64, canvas_pixels: u64) -> Option<Fidelity> {
        let limit = self.coverage_limit(canvas_pixels);
        if self.charge_within(pixels, limit) {
            return Some(Fidelity::Full);
        }
        let hard = limit.saturating_mul(REDUCED_COVERAGE_FACTOR);
        self.charge_within(pixels, hard)
            .then_some(Fidelity::Reduced)
    }

    fn charge_within(&self, pixels: u64, limit: u64) -> bool {
        let spent = self.coverage.get();
        if spent >= limit {
            return false;
        }
        self.coverage.set(spent.saturating_add(pixels));
        true
    }

    /// The weighted coverage charged so far.
    pub(crate) fn coverage_spent(&self) -> u64 {
        self.coverage.get()
    }

    /// How many meshes were scanned below device resolution.
    pub(crate) fn mesh_reduced(&self) -> usize {
        self.mesh_reduced.get()
    }

    /// How many mesh paints a [`MeshMeter`] has stopped part-way.
    pub(crate) fn mesh_cuts(&self) -> usize {
        self.mesh_cuts.get()
    }

    /// How many patch meshes were subdivided coarser to fit a ceiling.
    pub(crate) fn mesh_coarse(&self) -> usize {
        self.mesh_coarse.get()
    }
}

/// The bytes a running stream holds against its [`PageBudget`].
#[derive(Debug)]
pub(crate) struct Held<'a> {
    budget: &'a PageBudget,
    bytes: usize,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let held = &self.budget.held;
        held.set(held.get().saturating_sub(self.bytes));
    }
}

/// Raster bytes held for one nested content stream by
/// [`PageBudget::hold_nested`]; released on drop.
#[derive(Debug)]
pub(crate) struct NestedHold<'a> {
    budget: &'a PageBudget,
    bytes: u64,
}

impl Drop for NestedHold<'_> {
    fn drop(&mut self) {
        let nested = &self.budget.nested;
        nested.set(nested.get().saturating_sub(self.bytes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_holds_are_bounded_by_memory_and_released_on_drop() {
        let budget = PageBudget::default();
        let first = budget.hold_nested(60, 100);
        assert!(first.is_some());
        assert!(budget.hold_nested(41, 100).is_none());
        let second = budget.hold_nested(40, 100);
        assert!(second.is_some());
        drop((first, second));
        assert!(budget.hold_nested(100, 100).is_some());
    }

    #[test]
    fn shallow_paints_are_free_and_deep_ones_are_capped() {
        let limits = crate::RenderLimits::default().with_max_nested_paints(Some(50_000));
        let budget = PageBudget::with_limits(limits);
        for _ in 0..MAX_NESTED_PAINTS + 10 {
            assert!(budget.enter(1, 0).is_ok());
        }
        for _ in 0..MAX_NESTED_PAINTS {
            assert!(budget.enter(2, 0).is_ok());
        }
        assert_eq!(budget.enter(5, 0).err(), Some(Refusal::Paints));
        assert!(budget.enter(0, 0).is_ok());
    }

    #[test]
    fn nested_work_is_charged_per_stream_and_per_byte() {
        let limits =
            crate::RenderLimits::default().with_max_nested_work(Some(3 * NESTED_STREAM_WORK));
        let budget = PageBudget::with_limits(limits);
        assert!(budget.enter(1, 1 << 20).is_ok(), "depth 1 is free");
        assert!(budget.enter(2, 0).is_ok());
        assert!(budget.enter(2, NESTED_STREAM_WORK as usize).is_ok());
        assert_eq!(budget.enter(2, 0).err(), Some(Refusal::Work));
        assert_eq!(budget.enter_window(2, 0).err(), Some(Refusal::Work));
        assert!(budget.enter_window(1, 0).is_ok());
        assert_eq!(budget.nested_spent(0), None);
    }

    #[test]
    fn a_later_window_is_held_without_counting_a_paint() {
        let budget = PageBudget::default();
        let first = budget.enter(3, 10);
        assert!(first.is_ok());
        let window = budget.hold(MAX_PAGE_CONTENT - 10);
        assert!(window.is_ok());
        assert_eq!(budget.hold(1).err(), Some(Refusal::Content));
        drop(window);
        drop(first);
        assert_eq!(budget.nested_paints.get(), 1);
        assert!(budget.hold(MAX_PAGE_CONTENT).is_ok());
    }

    #[test]
    fn held_bytes_are_returned_when_the_stream_finishes() {
        let budget = PageBudget::default();
        let outer = budget.enter(0, MAX_PAGE_CONTENT - 10);
        assert!(outer.is_ok());
        assert_eq!(budget.enter(1, 11).err(), Some(Refusal::Content));
        {
            let inner = budget.enter(1, 10);
            assert!(inner.is_ok());
        }
        drop(outer);
        assert!(budget.enter(1, MAX_PAGE_CONTENT).is_ok());
    }

    #[test]
    fn coverage_refuses_every_paint_after_the_ceiling() {
        let budget = PageBudget::default();
        let canvas = MIN_COVERAGE / COVERAGE_PER_CANVAS / 4;
        assert!(budget.cover(MIN_COVERAGE - 1, canvas));
        assert!(budget.cover(1, canvas));
        assert!(!budget.cover(0, canvas));
        assert!(!budget.cover(1, canvas));
    }

    #[test]
    fn coverage_past_the_ceiling_is_reduced_then_refused() {
        let budget = PageBudget::default();
        let canvas = MIN_COVERAGE / COVERAGE_PER_CANVAS;
        assert_eq!(
            budget.cover_tiered(MIN_COVERAGE, canvas),
            Some(Fidelity::Full)
        );
        assert!(!budget.cover(1, canvas));
        let rest = MIN_COVERAGE * (REDUCED_COVERAGE_FACTOR - 1);
        assert_eq!(budget.cover_tiered(rest, canvas), Some(Fidelity::Reduced));
        assert_eq!(budget.cover_tiered(0, canvas), None);
    }

    #[test]
    fn a_large_canvas_raises_the_coverage_ceiling() {
        let budget = PageBudget::default();
        let canvas = MIN_COVERAGE;
        assert!(budget.cover(MIN_COVERAGE * 2, canvas));
        assert!(budget.cover(1, canvas));
        assert!(!budget.cover(1, MIN_COVERAGE / COVERAGE_PER_CANVAS));
    }
}
