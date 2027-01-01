//! Transparency groups: isolated, non-isolated and knockout child buffers.

use super::*;

/// The extra planes a **knockout** group needs — ISO 32000-1 §11.4.6,
/// §11.4.8.
///
/// # Why a knockout group needs state an ordinary one does not
///
/// In a knockout group each element composites against the group's
/// **initial** backdrop rather than against the elements beneath it, so
/// that backdrop has to survive the whole group rather than being consumed
/// by the first paint. And §11.4.8's recurrence carries two quantities
/// that cannot be recovered from the accumulated pixel afterwards:
///
/// - **`α_g`**, the group's own alpha *excluding* the backdrop, which
///   §11.4.4's backdrop removal divides by on the way out;
/// - **`f_g`**, the group's **shape**, which §11.4.6 requires *"shall be
///   computed in any group that is subsequently used as an element of a
///   knockout group"*.
///
/// # Shape and alpha are not the same number, and an opaque fixture
/// cannot tell
///
/// `α = f × q`. They coincide exactly when opacity is 1 — which is most
/// artwork — so a test built from opaque fills passes under both the
/// correct model and the collapsed one. §11.4.8 reads `(1 − f_si)` where
/// §11.4.4 reads `(1 − α_si)`: a knockout element **erases more** of what
/// is under it than an ordinary element does, and only a fixture with
/// `/ca < 1` can see the difference.
///
/// # What this costs, and why it is cheap here
///
/// Four planes: the initial backdrop's colorants and alpha (shared with
/// the buffer's own layout), plus `α_g` and `f_g`. Notably it needs **no
/// scratch buffer**, unlike `pdfcer_render::canvas::KnockoutTarget` — that one
/// must rasterise each element into a spare pixmap first, because
/// `tiny_skia` rasterises and composites in the same call and there is no
/// other way to recover an element's shape in isolation. A colorant paint
/// already arrives as a separate coverage mask, so `f_s` is simply the
/// coverage byte and `α_s` is that times the constant alpha. The
/// subtractive implementation is the simpler of the two, which is not the
/// direction one expects.
#[derive(Debug, Clone)]
pub(super) struct KnockoutPlanes {
    /// The group's initial backdrop colorants, `[C, M, Y, K]`.
    initial: [Vec<Chan>; 4],
    /// The group's initial backdrop SPOT tints, one plane per entry of the
    /// buffer's roster at the moment the group began (`Pass 239.0`). A
    /// plane allocated later in the group has no entry here and reads as
    /// `0.0` — "no ink of this colorant" was exactly true of the backdrop.
    initial_spots: Vec<Vec<Chan>>,
    /// The group's initial backdrop alpha, `α_0`.
    initial_alpha: Vec<Chan>,
    /// `α_gi` — the group's own accumulated alpha, excluding the backdrop.
    group_alpha: Vec<Chan>,
    /// `f_gi` — the group's own accumulated shape. Tracked because
    /// §11.4.6 makes it a `shall` for any group that may itself become an
    /// element of a knockout group, and because adding a plane later means
    /// revisiting every write site.
    group_shape: Vec<Chan>,
}

impl KnockoutPlanes {
    /// The group's initial backdrop at `idx`; unpainted past the planes' end.
    fn initial_at(&self, idx: usize) -> PixelCmyk {
        let mut s = [0.0; crate::compositor::MAX_SPOTS];
        for (slot, plane) in s.iter_mut().zip(&self.initial_spots) {
            *slot = at(plane, idx);
        }
        PixelCmyk {
            c: self.initial.each_ref().map(|p| at(p, idx)),
            s,
            a: at(&self.initial_alpha, idx),
        }
    }
}

impl CmykBuffer {
    /// The buffer's current content as a **premultiplied sRGB pixmap with
    /// its alpha intact** — a backdrop, not a finished page.
    ///
    /// # Why this exists at all, given that the round trip is what the
    /// whole module is here to delete
    ///
    /// Because two nested-drawing constructs read their backdrop rather
    /// than merely painting over it, and both would otherwise be handed
    /// **nothing**:
    ///
    /// - a **knockout** group (§11.4.6) composites every element against
    ///   the group's *initial* backdrop;
    /// - a **non-isolated** group (§11.4.4) composites its contents over a
    ///   copy of the backdrop and removes it again afterwards.
    ///
    /// Their interiors run in sRGB on a subtractive page (see
    /// `Canvas::group`), so the backdrop they read has to be sRGB too.
    /// Handing them a transparent buffer instead is not a smaller error —
    /// it is a **larger** one, and it is measured: routing a subtractive
    /// page's knockout groups over a transparent initial backdrop took
    /// suite `PCS1_161` from **2 traps to 15**, undoing `Pass 97.0c`'s
    /// knockout implementation on exactly the pages that test it.
    ///
    /// So the rule this function encodes is: *a round trip is worse than
    /// no round trip and better than no backdrop.* Every pixel it converts
    /// is counted as bridged, because that is what it is.
    ///
    /// # WHICH CONVERSION, AND WHY IT IS NOT THE CALIBRATED ONE
    ///
    /// pdfcer has **two** `DeviceCMYK` → sRGB transforms and they are for
    /// different jobs:
    ///
    /// | | transform | property |
    /// |---|---|---|
    /// | [`CmykBuffer::to_srgb_over_white`] | `pdfcer_color::color::cmyk_to_srgb_with` | **accurate** — a lattice fitted against a reference renderer |
    /// | **here** | [`crate::process::cmyk_to_rgb`] | **exactly invertible** — max-GCR, the precise inverse of `rgb_to_cmyk` |
    ///
    /// The collapse is a **terminal** conversion: nothing comes back, so
    /// accuracy is the only criterion. This one is one leg of a **round
    /// trip** — out to the group's sRGB interior and back through
    /// [`CmykBuffer::composite_srgb`] — so *invertibility* is the only
    /// criterion, and accuracy is irrelevant because the value never
    /// reaches a screen in this form.
    ///
    /// Mixing them is not a small error, and it was measured: converting
    /// the backdrop with the calibrated lattice and converting the result
    /// back with max-GCR left suite `PCS1_161` at **10 traps** against a
    /// pre-Pass baseline of **2**, because the two transforms are not
    /// inverses and every knockout element accumulated the difference.
    /// Using the invertible pair on both legs is what makes an untouched
    /// backdrop pixel survive the trip unchanged.
    ///
    /// # Not [`CmykBuffer::to_srgb_over_white`]
    ///
    /// That one is §11.4.7's **final** composite and returns an opaque
    /// page. A backdrop that arrived opaque would make every group think
    /// it was painting over a full sheet of white, which is the
    /// `α_b = 1.0` mistake `Pass 97.0a` removed from three separate
    /// functions in this crate. Alpha is preserved here precisely so that
    /// §11.4.4's formulas see the transparency they are written against.
    ///
    /// # Returns
    ///
    /// `None` if a `Pixmap` of this buffer's dimensions cannot be
    /// allocated.
    pub fn snapshot_srgb_backdrop(&mut self) -> Option<Pixmap> {
        let mut out = Pixmap::new(self.width, self.height)?;
        let dst = out.pixels_mut();
        for (idx, slot) in dst.iter_mut().enumerate() {
            let a = at(&self.alpha, idx).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            self.bridged = self.bridged.saturating_add(1);
            // THE NAIVE TRANSFORM, DELIBERATELY, AND NOT THE CALIBRATED
            // ONE. See this function's "Which conversion" section: this is
            // one leg of a ROUND TRIP and the return leg is
            // `overprint::rgb_to_cmyk`, of which this is the exact inverse.
            let (r, g, bl) = crate::process::cmyk_to_rgb(process_at(self, idx));
            let rgb = [r, g, bl];
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let q = |v: f32| (v.clamp(0.0, 1.0) * a * 255.0).round() as u8;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let a8 = (a * 255.0).round() as u8;
            if let Some(px) =
                tiny_skia::PremultipliedColorU8::from_rgba(q(rgb[0]), q(rgb[1]), q(rgb[2]), a8)
            {
                *slot = px;
            }
        }
        Some(out)
    }

    /// A cleared, page-sized child buffer for a transparency group —
    /// reused from the spare slot when one is there.
    ///
    /// Returns `None` only if no spare exists and a fresh allocation
    /// fails, which the caller treats exactly as it treats any other
    /// failed buffer allocation: the group does not run.
    pub fn take_child(&mut self) -> Option<Self> {
        match self.spare.take() {
            Some(b) => Some(*b),
            None => Self::new(self.width, self.height, self.intent, Some(self.max_bytes)),
        }
    }

    /// Does this buffer hold **any** marked pixel — i.e. is there a
    /// backdrop for a non-isolated group to see?
    ///
    /// # Why this is not just `dirty_region().is_some()`
    ///
    /// The dirty rectangle records where something was *written*, and a
    /// write of a fully transparent pixel counts. §11.4.5's substitution is
    /// about the backdrop being transparent, not about it being untouched:
    /// *"an isolated group's initial backdrop is transparent"*, so a
    /// backdrop that was written and is transparent anyway IS the isolated
    /// case and must take the one-walk path. Testing the rectangle alone
    /// would send it down the two-walk path, where the removal then divides
    /// by an `α_gn` it did not need to and returns the same answer more
    /// slowly — correct, but for no reason, on every page whose group sits
    /// over blank paper.
    ///
    /// The additive twin is `p.pixels().iter().any(|px| px.alpha() > 0)`,
    /// and this is the same test over the alpha plane, restricted to the
    /// only region that can be non-zero.
    ///
    /// # Cost
    ///
    /// One pass over the dirty rectangle's alpha, short-circuiting on the
    /// first marked pixel — so it is `O(1)` on the common case of a group
    /// over existing content and `O(area)` only when the answer is `false`.
    pub fn backdrop_present(&self) -> bool {
        let Some((x0, y0, x1, y1)) = dirty_region(self) else {
            return false;
        };
        (y0..y1).any(|y| {
            let row = y.saturating_mul(self.width) as usize;
            self.alpha
                .get(row.saturating_add(x0 as usize)..row.saturating_add(x1 as usize))
                .is_some_and(|span| span.iter().any(|a| *a > 0.0))
        })
    }

    /// A child buffer **pre-loaded with this buffer's own content** — the
    /// initial backdrop a non-isolated group (§11.4.4) is entitled to see.
    ///
    /// # Why this exists next to [`CmykBuffer::take_child`] rather than
    /// instead of it
    ///
    /// A non-isolated group is rendered **twice**, and the two runs need
    /// different starting states. Run 1 starts transparent, so its alpha is
    /// `α_gn` — the group's *own* accumulated alpha, with no backdrop in
    /// it — which is precisely the divisor §11.4.4's removal needs. Run 2
    /// starts from the backdrop, so its colour is the group composited
    /// *over* that backdrop, which is what the group's elements actually
    /// saw. Neither run alone is the answer; the answer is
    /// [`CmykBuffer::composite_non_isolated`] of the two.
    ///
    /// `take_child` gives run 1's buffer. This gives run 2's.
    ///
    /// # Why only the dirty rectangle is copied
    ///
    /// Outside it the parent is untouched, and an untouched buffer is all
    /// zeros — `α = 0`, every colorant `0` — which is byte-for-byte what a
    /// child returned by [`CmykBuffer::give_back_child`] already holds. So
    /// copying the rest would write zeros over zeros. This is not only an
    /// optimisation: it keeps the child's dirty rectangle equal to the
    /// parent's rather than the whole page, so the merge below and the
    /// eventual clear both stay proportional to what was actually painted.
    ///
    /// The additive twin (`Canvas::group`'s `Paint` arm) clones the whole
    /// `Pixmap` instead. That is not a disagreement — a `Pixmap` carries no
    /// dirty rectangle to preserve, so there is nothing there to be careful
    /// about.
    ///
    /// # Returns
    ///
    /// `None` on the same condition as [`CmykBuffer::take_child`]: no spare
    /// and no allocation. The caller falls back to the isolated
    /// approximation and counts it, rather than dropping the group.
    pub fn child_from_backdrop(&mut self) -> Option<Self> {
        let mut child = self.take_child()?;
        let Some((x0, y0, x1, y1)) = dirty_region(self) else {
            // Nothing painted, so the backdrop IS transparent, and a
            // transparent initial backdrop is §11.4.5's isolated case. The
            // cleared child is already correct; the caller's own
            // `backdrop_present` test normally means we never get here.
            return Some(child);
        };
        // The roster too (`Pass 239.0`): the backdrop a non-isolated group
        // sees includes its spot ink, and a child that started with an
        // empty roster showed the group a backdrop with every spot missing.
        // Cloned whole rather than per-rectangle because a roster is small
        // (at most `MAX_SPOTS` names and curves); the tints are copied over
        // the dirty rectangle like the process planes.
        child.spots = self
            .spots
            .iter()
            .map(|p| SpotPlane {
                colorant: p.colorant.clone(),
                tint: vec![0.0; p.tint.len()],
                lut: p.lut.clone(),
            })
            .collect();
        for y in y0..y1 {
            let row = y.saturating_mul(self.width) as usize;
            let (a, b) = (
                row.saturating_add(x0 as usize),
                row.saturating_add(x1 as usize),
            );
            for (dst, src) in child.planes.iter_mut().zip(&self.planes) {
                copy_span(dst, src, a..b);
            }
            for (dst, src) in child.spots.iter_mut().zip(self.spots.iter()) {
                copy_span(&mut dst.tint, &src.tint, a..b);
            }
            copy_span(&mut child.alpha, &self.alpha, a..b);
        }
        // The copied span counts as written: `give_back_child` clears only
        // the dirty rectangle, and a child handed back with backdrop still
        // in it would hand that backdrop to the NEXT group as if it were
        // its own content. Silent, and wrong in a way that grows with how
        // many groups a page has.
        mark_dirty(&mut child, (x0, y0, x1, y1));
        Some(child)
    }

    /// **§11.4.4's backdrop removal**, then §11.4.4's element formula —
    /// the subtractive twin of `canvas::composite_non_isolated_group`.
    ///
    /// `self` is the parent buffer, and on entry it still holds the frozen
    /// initial backdrop: nothing has been composited into it since the
    /// group began. That is what makes it readable as `C_0` here.
    ///
    /// * `iso` — run 1's buffer (started transparent). **Only its alpha is
    ///   read**, and that alpha is `α_gn`.
    /// * `nis` — run 2's buffer (started from the backdrop): the group's
    ///   colour accumulated *over* that backdrop.
    /// * `alpha` — §11.4.5's constant alpha at the `Do`.
    /// * `mask` — the soft mask's data, or `None`.
    ///
    /// # The removal divides by the UNMASKED `α_gn`
    ///
    /// The soft mask is not part of the group's own accumulation — §11.4.5
    /// applies it to the *finished* result — so masking before the removal
    /// would divide by the wrong number and shift the group's **colour**,
    /// not merely its opacity. The mask is therefore applied to `source.a`
    /// after [`remove_backdrop_cmyk`] has run, never before. This is the
    /// same ordering the additive path documents, and it is the one an
    /// implementation gets wrong by calling an existing `apply_mask` on the
    /// child buffer first because that is the shorter line of code.
    ///
    /// # Why the walk is over `iso`'s dirty rectangle
    ///
    /// Where the group marked nothing, `α_gn` is zero and §11.4.4's result
    /// is unreachable whatever colour `nis` holds there — `nis` holds the
    /// backdrop unchanged, and compositing the backdrop onto itself is the
    /// one operation §11.4.3 forbids (*"the backdrop's contribution … shall
    /// be applied only once"*). Walking `nis`'s rectangle instead would do
    /// exactly that over the whole backdrop, which is why the choice of
    /// rectangle here is a correctness question and not a performance one.
    ///
    /// # Returns
    ///
    /// The number of pixels changed.
    pub fn composite_non_isolated(
        &mut self,
        iso: &Self,
        nis: &Self,
        alpha: Chan,
        blend: Blend,
        mask: Option<&[u8]>,
    ) -> u32 {
        debug_assert_eq!((iso.width, iso.height), (self.width, self.height));
        debug_assert_eq!((nis.width, nis.height), (self.width, self.height));
        let alpha = alpha.clamp(0.0, 1.0);
        let Some((x0, y0, x1, y1)) = dirty_region(iso) else {
            return 0;
        };
        let map = self.spot_map_from(nis);
        mark_dirty(self, (x0, y0, x1, y1));
        let mut changed = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = y.saturating_mul(self.width).saturating_add(x) as usize;
                let agn = at(&iso.alpha, idx);
                if agn <= 0.0 {
                    continue;
                }
                let backdrop = self.pixel(idx);
                let mut over = nis.pixel(idx);
                // The child's spot planes in THIS buffer's index space, so
                // the removal below subtracts the right backdrop plane from
                // the right group plane (`Pass 239.0`).
                over.s = remap_spots(over.s, &map);
                let c = remove_backdrop_cmyk(over, backdrop, agn);
                // §11.4.4's removal is per component, and a spot plane is a
                // component: the same formula, applied to each plane the
                // group carried. `remove_backdrop_cmyk` is left on its four
                // channels rather than widened, because its tests pin that
                // arithmetic and the spot arm is one line.
                let s = pdfcer_ink::pixel::remove_backdrop_spots(over, backdrop, agn);
                let m = mask.map_or(1.0, |d| d.get(idx).map_or(1.0, |v| Chan::from(*v) / 255.0));
                // Shape is the group's own `f_g`, unscaled by the outer
                // constant alpha -- §11.4.5 scales alpha and leaves shape
                // alone. `composite_at` ignores shape outside a knockout
                // group, but passing the scaled value would be a latent
                // bug the moment this buffer ever is one.
                let source = PixelCmyk {
                    c,
                    s,
                    a: agn * alpha * m,
                };
                if self.composite_at(idx, source, agn, blend) {
                    changed = changed.saturating_add(1);
                }
            }
        }
        changed
    }

    /// Hand a finished child buffer back for the next group to use.
    ///
    /// Clears **only the rectangle the child actually wrote**, which is
    /// what makes reuse cheaper than reallocation, and resets every piece
    /// of per-group state so the next group cannot inherit any of it:
    ///
    /// - the **dirty rectangle**, or the next group would clear more than
    ///   it wrote and report a merge region larger than its own marks;
    /// - the **knockout planes**, which are `Option` and whose presence
    ///   changes which clause every composite obeys (§11.4.8 instead of
    ///   §11.4.4);
    /// - the **disclosure counters**, which the caller has already folded
    ///   into the parent with `absorb_counters` and which would otherwise
    ///   be counted once per subsequent sibling.
    ///
    /// The child's own spare is dropped rather than chained, so the memory
    /// held between groups stays `O(depth)`.
    pub fn give_back_child(&mut self, mut child: Self) {
        if let Some((x0, y0, x1, y1)) = dirty_region(&child) {
            for y in y0..y1 {
                let row = y.saturating_mul(child.width) as usize;
                let (a, b) = (
                    row.saturating_add(x0 as usize),
                    row.saturating_add(x1 as usize),
                );
                for plane in &mut child.planes {
                    clear_span(plane, a..b);
                }
                for plane in &mut child.spots {
                    clear_span(&mut plane.tint, a..b);
                }
                clear_span(&mut child.alpha, a..b);
            }
        }
        // The roster goes too (`Pass 239.0`): the next group starts with
        // the roster IT is given, and a child handed back with planes still
        // named would hand the next group a roster it never asked for --
        // with the spot ink cleared above, but with indices that no longer
        // mean what the merge assumes.
        child.spots.clear();
        child.dirty = None;
        child.knockout = None;
        child.bridged = 0;
        child.groups_approximated = 0;
        child.unbridged_images = 0;
        child.spots_flattened.clear();
        child.native_images_pixels = 0;
        child.spare = None;
        self.spare = Some(Box::new(child));
    }

    /// Borrow the reusable coverage mask, leaving `None` behind.
    ///
    /// Take/put rather than a `&mut` accessor because the caller needs the
    /// mask **and** the buffer mutably at the same time — it rasterises
    /// into the first and composites into the second — and those are two
    /// mutable borrows of one struct. Moving the mask out for the duration
    /// is the cheap, obvious way to say that, and it costs an `Option`
    /// discriminant.
    ///
    /// A caller that takes must put back; one that does not merely makes
    /// the next paint allocate its own, which is the pre-fix behaviour and
    /// is slow rather than wrong.
    pub fn take_coverage(&mut self) -> Option<Mask> {
        self.coverage.take()
    }

    /// Return the coverage mask borrowed by [`CmykBuffer::take_coverage`].
    pub fn put_coverage(&mut self, mask: Mask) {
        self.coverage = Some(mask);
    }

    /// Turn a fresh buffer into a **knockout group accumulator** over
    /// `initial` — ISO 32000-1 §11.4.6, §11.4.8.
    ///
    /// # The initialisation, which is where the clause is easy to misread
    ///
    /// §11.4.8 initialises `C_0 = C_b`, `α_0 = α_b`, and — crucially —
    /// `f_g0 = α_g0 = 0` **unconditionally**, isolated or not. So the
    /// accumulator *starts as the backdrop* while the group's own alpha
    /// and shape start at zero, and the whole of the isolation difference
    /// lives in the value of `C_b`/`α_b` rather than in a second branch.
    /// That is the single most useful structural fact in the clause and it
    /// is stated nowhere in it.
    ///
    /// Pass a transparent `initial` for an isolated knockout group; pass a
    /// copy of the parent's current content for a non-isolated one.
    ///
    /// # Returns
    ///
    /// `None` if the extra planes cannot be allocated.
    pub fn into_knockout(mut self, initial: &Self) -> Option<Self> {
        let n = (self.width as usize).checked_mul(self.height as usize)?;
        // A REAL CHECK, NOT A `debug_assert`, AND THIS IS THE ONE SITE IN
        // THIS FILE THAT EARNS THE DIFFERENCE.
        //
        // Every other dimension guard here fails LOUDLY when it is violated:
        // the compositing loops index by `y * width + x`, so a mismatched
        // operand runs off the end and panics even in the shipping build. That
        // makes a `debug_assert` an adequate tripwire — it names the cause in a
        // debug run, and release still refuses to produce wrong pixels.
        //
        // This one is different. The two lines below **replace this buffer's
        // planes wholesale** with clones of `initial`'s. If `initial` were
        // larger, every plane would be longer than `width * height`, every
        // subsequent `idx` would address the wrong pixel, and nothing would
        // ever run off the end. The output would simply be sheared — silently,
        // in release, with no panic and no diagnostic.
        //
        // `debug_assert` is compiled out of the build operators run, so the
        // only guard against that was one that is not there when it matters.
        // Its violation is invisible rather than fatal, so it is checked.
        //
        // Unreachable today — `Canvas::begin_knockout_group` binds `(w, h)`
        // once and builds both buffers from it, five lines apart. So this costs
        // one comparison on a path taken once per knockout group, and buys a
        // wrong-pixel class that would otherwise have no detector at all.
        // `None` is already this function's "cannot build the group" answer, so
        // the refusal needs no new vocabulary.
        if initial.width != self.width
            || initial.height != self.height
            || initial.alpha.len() != n
            || initial.planes.iter().any(|p| p.len() != n)
        {
            return None;
        }
        // C_0 = C_b, α_0 = α_b: the accumulator IS the backdrop at element
        // zero. Copying rather than referencing because the backdrop must
        // survive every element while the accumulator is overwritten by
        // each one.
        self.planes = initial.planes.clone();
        self.alpha = initial.alpha.clone();
        // And the backdrop's SPOT planes, roster and all (`Pass 239.0`).
        // Until this the accumulator started with the backdrop's four
        // process planes and an EMPTY roster, so a spot beneath a knockout
        // group was gone before the group's first element — the "knockout
        // groups drop spot ink" approximation `NEXT_SESSION.md` named.
        // Cloning the roster also aligns the child's plane indices with the
        // parent's, which the name-mapped merge no longer depends on but
        // which keeps the common case a straight copy.
        self.spots = initial.spots.clone();
        // The accumulator STARTS as the backdrop, so everything the
        // backdrop touched is already written here.
        self.dirty = initial.dirty;
        self.knockout = Some(Box::new(KnockoutPlanes {
            initial: initial.planes.clone(),
            initial_spots: initial.spots.iter().map(|p| p.tint.clone()).collect(),
            initial_alpha: initial.alpha.clone(),
            group_alpha: vec![0.0; n],
            group_shape: vec![0.0; n],
        }));
        Some(self)
    }

    /// The knockout group's **result**: §11.4.4's backdrop removal applied,
    /// alpha replaced by the group's own `α_g`.
    ///
    /// # Why the alpha is replaced rather than kept
    ///
    /// Because the accumulator's `α_i` includes the backdrop that was
    /// composited into it at element zero, and the parent is about to
    /// composite this result **onto that same backdrop again**. §11.4.3
    /// states the requirement — *"the backdrop's contribution … shall be
    /// applied only once"* — and §11.4.4's `C_n + (C_n − C_0)·(α_0/α_gn −
    /// α_0)` together with `α = α_gn` is how it is met. Returning `α_i`
    /// here instead is the double-count, and it darkens every non-isolated
    /// knockout group by exactly its own backdrop.
    ///
    /// # Returns
    ///
    /// An ordinary (non-knockout) buffer the caller can composite with
    /// [`CmykBuffer::composite_buffer`]. `self` is consumed because the
    /// accumulator is meaningless afterwards.
    #[must_use]
    pub fn finish_knockout(mut self) -> Self {
        let Some(ko) = self.knockout.take() else {
            return self;
        };
        // Backdrop removal only where the group was written; elsewhere
        // `α_g` is zero and the correction is the identity.
        let Some((x0, y0, x1, y1)) = dirty_region(&self) else {
            return self;
        };
        let width = self.width;
        for idx in (y0..y1).flat_map(move |y| {
            let row = y.saturating_mul(width);
            (x0..x1).map(move |x| row.saturating_add(x) as usize)
        }) {
            let ag = at(&ko.group_alpha, idx);
            let accum = self.pixel(idx);
            let initial = ko.initial_at(idx);
            let c = remove_backdrop_cmyk(accum, initial, ag);
            // §11.4.4's removal on the spot planes too (`Pass 239.0`): the
            // same `C_n + (C_n − C_0)·(α_0/α_gn − α_0)`, per plane. This
            // wrote `[0.0; MAX_SPOTS]` until then and threw away every spot
            // the group's elements had carried.
            let s = pdfcer_ink::pixel::remove_backdrop_spots(accum, initial, ag);
            self.set_pixel(idx, PixelCmyk { c, s, a: ag });
        }
        self
    }

    /// One pixel of an overprinted paint when this buffer is a knockout
    /// group; `None` when it is not one and the caller composites as usual.
    ///
    /// A knockout group's backdrop for every element is its initial one
    /// (ISO 32000-2 §11.4.6), so `CompatibleOverprint` (§11.7.4.3, Table
    /// 149) selects per colorant between the source and that backdrop, and
    /// the selection is what the element paints: the knockout recurrence
    /// then records its alpha and shape like any other element's. Writing
    /// the pixel directly would leave the group's alpha at zero there, and
    /// the group would composite as if the paint had never been made.
    pub(super) fn overprint_in_knockout(
        &mut self,
        idx: usize,
        rules: [pdfcer_ink::overprint::ComponentRule; 4],
        source: ([Chan; 4], [Option<Chan>; crate::compositor::MAX_SPOTS]),
        shape: Chan,
        alpha: Chan,
    ) -> Option<bool> {
        let initial = self.knockout.as_deref()?.initial_at(idx);
        // §11.3.3's colour term with `B` already evaluated: the blend
        // result where there is backdrop, the source alone where not.
        let ab = initial.a.clamp(0.0, 1.0);
        let mix = |alone: Chan, over: Chan| ab.mul_add(over - alone, alone);
        let mut px = initial;
        for (((o, &b), &s), rule) in px.c.iter_mut().zip(&initial.c).zip(&source.0).zip(&rules) {
            *o = mix(rule.apply(0.0, s), rule.apply(b, s));
        }
        for (slot, stated) in px.s.iter_mut().zip(&source.1) {
            *slot = stated.map_or_else(|| mix(0.0, *slot), |tint| tint);
        }
        px.a = shape * alpha;
        Some(self.composite_at_with(idx, px, shape, Blend::Normal, SpotSource::Paint))
    }

    /// Composite one element at `idx`, dispatching between §11.4.4 and
    /// §11.4.8.
    ///
    /// `shape` is the element's coverage; `source.a` is that coverage
    /// times its constant alpha. In the ordinary case the shape is unused —
    /// §11.4.4 never reads it — and in the knockout case both are read,
    /// separately, which is the entire reason they are two parameters.
    ///
    /// Returning `bool` rather than writing unconditionally lets the
    /// callers keep their changed-pixel tallies without each one repeating
    /// the dispatch.
    pub(super) fn composite_at(
        &mut self,
        idx: usize,
        source: PixelCmyk,
        shape: Chan,
        blend: Blend,
    ) -> bool {
        self.composite_at_with(idx, source, shape, blend, SpotSource::Paint)
    }

    /// [`Self::composite_at`] with an explicit [`SpotSource`].
    ///
    /// Under [`SpotSource::Preserve`] the spot planes are restored to the
    /// backdrop's values AFTER the composite rather than by feeding the
    /// backdrop's tints in as the source: a separable blend `B(c_b, c_b)` is
    /// not `c_b` (multiply squares it), and Table 149's `c_b` means the
    /// backdrop value itself, untouched.
    pub(super) fn composite_at_with(
        &mut self,
        idx: usize,
        source: PixelCmyk,
        shape: Chan,
        blend: Blend,
        spot_source: SpotSource,
    ) -> bool {
        let before = self.pixel(idx);
        let after = if let Some(ko) = self.knockout.as_deref_mut() {
            let initial = ko.initial_at(idx);
            let (px, ag) = composite_element_knockout_cmyk(
                initial,
                before,
                source,
                shape,
                at(&ko.group_alpha, idx),
                blend,
            );
            put(&mut ko.group_alpha, idx, ag);
            // f_gi = Union(f_g(i−1), f_si) — the shape recurrence, which
            // §11.4.8 gives the same form as the alpha one with `f` in
            // place of `α`.
            let f_prev = at(&ko.group_shape, idx);
            put(
                &mut ko.group_shape,
                idx,
                crate::compositor::union_(f_prev, shape.clamp(0.0, 1.0)),
            );
            px
        } else {
            composite_element_cmyk(before, source, blend)
        };
        let after = match spot_source {
            SpotSource::Paint => after,
            SpotSource::Preserve => PixelCmyk {
                s: before.s,
                ..after
            },
        };
        self.set_pixel(idx, after);
        after != before
    }
}

/// Copy `src[span]` over `dst[span]` when both planes hold the span.
pub(super) fn copy_span(dst: &mut [Chan], src: &[Chan], span: std::ops::Range<usize>) {
    if let (Some(d), Some(s)) = (dst.get_mut(span.clone()), src.get(span)) {
        d.copy_from_slice(s);
    }
}

/// Zero `plane[span]` when the plane holds the span.
pub(super) fn clear_span(plane: &mut [Chan], span: std::ops::Range<usize>) {
    if let Some(s) = plane.get_mut(span) {
        s.fill(0.0);
    }
}
