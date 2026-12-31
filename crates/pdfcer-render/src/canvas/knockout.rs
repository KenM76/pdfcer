//! Knockout groups (§11.4.6): the entry points and the `KnockoutTarget`
//! accumulator every element of one composites into.

use super::*;

impl Canvas<'_> {
    /// Render a **knockout group** (§11.4.6) and composite its result.
    ///
    /// # Why this is a separate entry point rather than a flag inside
    /// [`Canvas::group`]
    ///
    /// Because the two differ in *where the elements are composited*, not
    /// in how the result is composited afterwards. An ordinary group's
    /// elements go into one buffer and the group's own code never sees
    /// them individually; a knockout group's elements each need their own
    /// rasterisation, their own shape, and a read of a backdrop the buffer
    /// no longer holds. That is a different target type
    /// ([`KnockoutTarget`]), and swapping the target is the whole change.
    ///
    /// # The initial backdrop
    ///
    /// * **isolated** — fully transparent, per §11.4.5.
    /// * **non-isolated** — a frozen copy of the parent at group entry.
    ///   A copy, not a view: §11.4.6's `b = 0` means every element reads
    ///   the *same* backdrop, and the parent is about to be written to.
    ///
    /// Inside another knockout group the copy is taken from **that**
    /// group's initial backdrop, not from its accumulator — §11.4.6
    /// NOTE 6's nesting rule, handled where the copy is made so a caller
    /// cannot get it wrong.
    ///
    /// # Why the content stream is walked ONCE here
    ///
    /// [`Canvas::group`] runs a non-isolated group twice to recover
    /// `α_gn`. A knockout target does not need that: it accumulates
    /// `α_gi` as its own plane while the elements arrive, because it has
    /// to see them individually anyway. The second walk was always a
    /// consequence of *not* seeing them.
    pub(super) fn knockout_group<R>(
        &mut self,
        paint: LayerPaint,
        isolated: bool,
        mask: Option<&Mask>,
        mut f: impl FnMut(&mut Canvas<'_>) -> (R, bool),
    ) -> Option<GroupOutcome<R>> {
        let (w, h) = (self.width(), self.height());
        let initial = if isolated {
            Pixmap::new(w, h)?
        } else {
            match self {
                Self::Paint(p) => (*p).clone(),
                // §11.4.6 NOTE 6: the inner group inherits the OUTER
                // group's initial backdrop, not its accumulated result.
                Self::Knockout(k) => k.initial.clone(),
                // A NON-ISOLATED knockout group on a subtractive page
                // gets the ISOLATED backdrop, and that is a named
                // approximation rather than an oversight: the backdrop is
                // ink and this buffer is screen colour, so there is
                // nothing to copy that would not go through the very round
                // trip the colorant buffer exists to delete. §11.4.8's
                // alpha recurrence is identical either way (`α_gb` is
                // always zero in a knockout group), so what is lost is
                // confined to `C_b` and `α_b`.
                Self::Record(_) => Pixmap::new(w, h)?,
                // THE ROUND TRIP THAT IS WORSE THAN NOT DOING ONE AND
                // BETTER THAN HAVING NO BACKDROP AT ALL, and the numbers
                // are in `snapshot_srgb_backdrop`'s own docs: handing a
                // subtractive page's knockout groups a TRANSPARENT initial
                // backdrop took suite `PCS1_161` from 2 traps to 15. A
                // knockout group's entire definition is "composite against
                // the group's initial backdrop"; give it nothing and it
                // knocks out against nothing.
                Self::Cmyk(b) => b.snapshot_srgb_backdrop()?,
            }
        };
        let mut target = KnockoutTarget::new(initial)?;
        let (result, _dependent) = {
            let mut sub = Canvas::Knockout(&mut target);
            f(&mut sub)
        };
        let approximated = target.approximated;
        match self {
            Self::Paint(p) => target.finish(p, paint, mask),
            Self::Knockout(k) => {
                let mut r = target.result_pixmap();
                if let Some(m) = mask {
                    apply_mask(&mut r, m);
                }
                k.element_from_pixmap(&r, paint.opacity.clamp(0.0, 1.0), layer_blend(paint));
            }
            // Unreachable -- see the note on the `initial` match above.
            // A real knockout result would still be bridgeable, so the arm
            // does the bridgeable thing rather than dropping the group.
            Self::Cmyk(b) => {
                let r = target.result_pixmap();
                bridge_layer_into_cmyk(b, &r, paint, mask);
            }
            Self::Record(_) => {}
        }
        Some(GroupOutcome {
            result,
            backdrop_rerun: false,
            knockout_approximated: approximated,
        })
    }
}

impl Canvas<'_> {
    /// §11.4.6 / §11.4.8 on a **subtractive** canvas.
    ///
    /// # Why this is a separate method from [`Canvas::knockout_group`] and
    /// not a branch inside it
    ///
    /// Because it needs no [`KnockoutTarget`] at all, and the reason is
    /// structural rather than incidental. `KnockoutTarget` exists to
    /// recover an element's **shape** in isolation, which it can only do by
    /// rasterising each element into a spare pixmap first — `tiny_skia`
    /// rasterises and composites in one call and offers no way to see the
    /// coverage it used. A subtractive paint already arrives as a coverage
    /// mask plus a colour, so `f_s` is the coverage byte and `α_s` is that
    /// times the constant alpha, both available per pixel with nothing to
    /// reconstruct. The whole scratch-buffer-and-accumulate dance
    /// disappears.
    ///
    /// The knockout state therefore lives on the buffer itself
    /// (`CmykBuffer::into_knockout`) and every composite dispatches on it,
    /// which also means a knockout group nested inside another one needs no
    /// special handling here: the inner group's own buffer carries its own
    /// state.
    ///
    /// # Isolation
    ///
    /// Expressed entirely as the identity of the initial backdrop, exactly
    /// as it is in the additive path: transparent for an isolated group, a
    /// copy of the parent's current content for a non-isolated one.
    /// §11.4.8's alpha recurrence is the same either way — `α_gb` is
    /// identically zero in a knockout group — so there is no second branch.
    ///
    /// # Returns
    ///
    /// `None` if a buffer could not be allocated, with the same contract as
    /// [`Canvas::group`]: `f` was never called.
    pub(super) fn knockout_group_cmyk<R>(
        &mut self,
        paint: LayerPaint,
        isolated: bool,
        mask: Option<&Mask>,
        mut f: impl FnMut(&mut Canvas<'_>) -> (R, bool),
    ) -> Option<GroupOutcome<R>> {
        let Self::Cmyk(parent) = self else {
            return None;
        };
        let (w, h, intent) = (parent.width(), parent.height(), parent.intent());
        // The parent's own ceiling, so a group cannot decline to composite
        // on a page whose buffer was already paid for. See
        // `CmykBuffer::max_bytes`.
        let max_bytes = Some(parent.max_bytes());
        let initial = if isolated {
            crate::cmyk_buffer::CmykBuffer::new(w, h, intent, max_bytes)?
        } else {
            // A full copy of the parent, which is what §11.4.8's `C_b` is.
            // Expensive and unavoidable: the backdrop has to survive every
            // element of the group while the accumulator is overwritten by
            // each one.
            parent.clone()
        };
        let mut child = crate::cmyk_buffer::CmykBuffer::new(w, h, intent, max_bytes)?
            .into_knockout(&initial)?;
        let (result, _dependent) = {
            let mut sub = Canvas::Cmyk(&mut child);
            f(&mut sub)
        };
        let mut done = child.finish_knockout();
        if let Some(m) = mask {
            done.apply_mask(m);
        }
        parent.absorb_counters(&done);
        let blend = layer_blend(paint);
        parent.composite_buffer(&done, paint.opacity.clamp(0.0, 1.0), blend);
        Some(GroupOutcome {
            result,
            backdrop_rerun: false,
            // ZERO, and that is the claim this method makes: nothing was
            // approximated. Every element of this group composited through
            // §11.4.8's own formula, in the space the page declared.
            knockout_approximated: 0,
        })
    }
}

/// A **knockout group**'s accumulation state — ISO 32000-1 §11.4.6 /
/// §11.4.8.
///
/// # Why a knockout group needs a type and an isolated one does not
///
/// In an ordinary group every element composites onto the result of the
/// elements beneath it, which is exactly what painting into one buffer
/// *is*. In a knockout group every element composites onto the group's
/// **initial** backdrop instead, and the accumulated result is a weighted
/// average taken with the element's own **shape** as the weight. Neither
/// quantity survives being painted into a shared buffer: the initial
/// backdrop is overwritten by the first element, and the shape is fused
/// with the opacity the moment the two are multiplied into one alpha.
///
/// So this type holds four planes where a `Pixmap` holds one:
///
/// | field | standard's name | why it cannot be folded into `accum` |
/// |---|---|---|
/// | [`Self::initial`] | `⟨C_0, α_0⟩` | read by **every** element; `accum` no longer holds it after the first |
/// | [`Self::accum`] | `⟨C_i, α_i⟩` | the running result, including the backdrop |
/// | [`Self::group_alpha`] | `α_gi` | excludes the backdrop; `α_i` includes it, and `α_i > α_gi` whenever `α_0 > 0` |
/// | [`Self::group_shape`] | `f_gi` | `f ≠ α` for any element with `q < 1`, and §11.4.6 makes computing it a `shall` for a group used inside another knockout group |
///
/// # Why the fixtures for this must set `/ca < 1`
///
/// Knockout and non-knockout are **identical** when every element is
/// opaque: `q_s = 1` gives `α_s = f_s`, and the two recurrences coincide
/// term for term (§11.4.6). A test built from opaque fills therefore
/// passes under both the correct implementation and the collapsed one,
/// which is why every knockout test in this crate sets a fractional alpha.
pub(crate) struct KnockoutTarget {
    /// `⟨C_0, α_0⟩` — the group's initial backdrop, frozen at group entry.
    /// Fully transparent for an isolated knockout group, which is the
    /// whole of what `/I` changes here.
    pub(super) initial: Pixmap,
    /// `⟨C_i, α_i⟩` — the accumulated result, **including** the initial
    /// backdrop.
    pub(super) accum: Pixmap,
    /// `α_gi` — the group's own accumulated alpha, **excluding** the
    /// initial backdrop. This is what the group returns as its `α`.
    pub(super) group_alpha: Vec<f32>,
    /// `f_gi` — the group's own accumulated shape. Returned as the group's
    /// `f`, which matters when this group is itself an element of another
    /// knockout group (§11.4.6's `shall`).
    pub(super) group_shape: Vec<f32>,
    /// Reused per element, so a group with a thousand elements allocates
    /// one page-sized buffer rather than a thousand. Cleared over each
    /// element's own device bounds only.
    pub(super) scratch: Pixmap,
    /// Elements that could not be given knockout semantics because they
    /// read the destination back (`Canvas::pixmap_mut`). Surfaced by the
    /// caller; never silently zero.
    pub(super) approximated: usize,
}

/// The group alpha `α_g` for a pixel only a destination-reading paint
/// (`Canvas::pixmap_mut`) changed, which therefore has no `α_g` of its own.
///
/// It is the value whose union with the initial alpha `α_0` gives the pixel's
/// accumulated alpha `α_n` (ISO 32000-2 §11.4.4, `α = Union(α_0, α_g)`). Over an opaque backdrop
/// any `α_g > 0` composites back to the accumulated colour, and `1` needs no
/// clamping in the backdrop removal, so that is the one taken there. The
/// paint then layers as in a non-knockout group, which is what the
/// `knockout_approximated` count already discloses, instead of vanishing.
fn direct_write_alpha(initial: u8, accum: u8) -> f32 {
    let (a0, an) = (f32::from(initial) / 255.0, f32::from(accum) / 255.0);
    if a0 >= 1.0 {
        1.0
    } else {
        ((an - a0) / (1.0 - a0)).clamp(0.0, 1.0)
    }
}

impl KnockoutTarget {
    /// Build the state for a knockout group whose initial backdrop is
    /// `initial`.
    ///
    /// Returns `None` if either page-sized buffer cannot be allocated, with
    /// the same contract [`Canvas::group`] has: the caller falls back and
    /// discloses rather than dropping content.
    pub(crate) fn new(initial: Pixmap) -> Option<Self> {
        let scratch = Pixmap::new(initial.width(), initial.height())?;
        let n = (initial.width() as usize) * (initial.height() as usize);
        Some(Self {
            accum: initial.clone(),
            group_alpha: vec![0.0; n],
            group_shape: vec![0.0; n],
            scratch,
            initial,
            approximated: 0,
        })
    }

    /// Device-pixel bounds to touch, from a paint's `f32` bounds.
    ///
    /// One pixel of padding on every side, because anti-aliased coverage
    /// reaches a fraction outside the geometric bound and a knockout
    /// element that stops one pixel short leaves a seam of the element
    /// beneath it showing — the exact artefact knockout exists to prevent.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(super) fn region(&self, bounds: Option<DeviceBounds>) -> (u32, u32, u32, u32) {
        let (w, h) = (self.accum.width(), self.accum.height());
        bounds.map_or((0, 0, w, h), |b| {
            (
                (b.left - 1.0).floor().max(0.0) as u32,
                (b.top - 1.0).floor().max(0.0) as u32,
                (((b.right + 1.0).ceil().max(0.0)) as u32).min(w),
                (((b.bottom + 1.0).ceil().max(0.0)) as u32).min(h),
            )
        })
    }

    /// Rasterise one element into the scratch buffer and accumulate it by
    /// §11.4.8.
    ///
    /// `paint_into` must draw at **full opacity**, so the scratch's alpha
    /// channel comes back as pure coverage — `f_s`. `q_s` is the constant
    /// opacity that was taken out of the paint to make that true.
    pub(super) fn element(
        &mut self,
        bounds: Option<DeviceBounds>,
        q_s: f32,
        blend: BlendMode,
        paint_into: impl FnOnce(&mut Pixmap),
    ) {
        let (x0, y0, x1, y1) = self.region(bounds);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // Clear only what will be read. A page-sized clear per element is
        // the difference between a knockout group costing what its marks
        // cost and costing what the page costs, times the element count.
        clear_region(&mut self.scratch, (x0, y0, x1, y1));
        paint_into(&mut self.scratch);
        let blend = crate::compositor::blend_from_tiny_skia(blend)
            .unwrap_or(crate::compositor::Blend::Normal);
        self.accumulate((x0, y0, x1, y1), q_s, blend, |k, idx| {
            k.scratch.pixels().get(idx).map_or(([0.0; 3], 0.0), |&p| {
                let px = crate::compositor::Pixel::from_premultiplied(p);
                (px.c, px.a)
            })
        });
    }

    /// Accumulate an already-rendered buffer as one element — the child
    /// group / annotation-layer case.
    ///
    /// `f_s` comes from the buffer's alpha, which for a group is `α_gn`;
    /// using it as the shape too is the `f_g ≈ α_g` approximation §11.4.6
    /// permits exactly when every element inside that child had `q = 1`.
    /// pdfcer takes it because the alternative is a fifth plane threaded
    /// through every nested group for a difference that only appears when a
    /// translucent element sits inside a translucent group inside a
    /// knockout group.
    pub(super) fn element_from_pixmap(
        &mut self,
        buf: &Pixmap,
        q_s: f32,
        blend: crate::compositor::Blend,
    ) {
        let region = (0, 0, self.accum.width(), self.accum.height());
        self.accumulate_from(region, q_s, blend, buf, None);
    }

    /// The child-group case where the child is **non-isolated** and its
    /// interior blended against something: §11.4.4's backdrop removal is
    /// applied against **this group's** initial backdrop before the result
    /// is accumulated.
    pub(super) fn element_from_non_isolated(
        &mut self,
        iso: &Pixmap,
        nis: &Pixmap,
        q_s: f32,
        blend: crate::compositor::Blend,
    ) {
        let region = (0, 0, self.accum.width(), self.accum.height());
        self.accumulate_from(region, q_s, blend, iso, Some(nis));
    }

    /// Shared body of the two buffer-sourced element paths.
    pub(super) fn accumulate_from(
        &mut self,
        region: (u32, u32, u32, u32),
        q_s: f32,
        blend: crate::compositor::Blend,
        shape_source: &Pixmap,
        colour_over_backdrop: Option<&Pixmap>,
    ) {
        use crate::compositor::{Pixel, remove_backdrop};
        let width = self.accum.width();
        let (x0, y0, x1, y1) = region;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = (y * width + x) as usize;
                let Some(&shape_px) = shape_source.pixels().get(idx) else {
                    continue;
                };
                let s = Pixel::from_premultiplied(shape_px);
                if s.a <= 0.0 {
                    continue;
                }
                let c = match colour_over_backdrop {
                    None => s.c,
                    Some(nis) => {
                        let (Some(&initial), Some(&over)) =
                            (self.initial.pixels().get(idx), nis.pixels().get(idx))
                        else {
                            continue;
                        };
                        remove_backdrop(
                            Pixel::from_premultiplied(over),
                            Pixel::from_premultiplied(initial),
                            s.a,
                        )
                    }
                };
                self.accumulate_one(idx, c, s.a, q_s, blend);
            }
        }
    }

    /// Per-pixel accumulation shared by every element kind.
    pub(super) fn accumulate(
        &mut self,
        region: (u32, u32, u32, u32),
        q_s: f32,
        blend: crate::compositor::Blend,
        read: impl Fn(&Self, usize) -> ([f32; 3], f32),
    ) {
        let width = self.accum.width();
        let (x0, y0, x1, y1) = region;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = (y * width + x) as usize;
                let (c, f_s) = read(self, idx);
                if f_s <= 0.0 {
                    continue;
                }
                self.accumulate_one(idx, c, f_s, q_s, blend);
            }
        }
    }

    /// §11.4.8, one pixel.
    pub(super) fn accumulate_one(
        &mut self,
        idx: usize,
        c: [f32; 3],
        f_s: f32,
        q_s: f32,
        blend: crate::compositor::Blend,
    ) {
        use crate::compositor::{Pixel, composite_element_knockout, union_};
        let (Some(&initial), Some(&accum), Some(&group_alpha)) = (
            self.initial.pixels().get(idx),
            self.accum.pixels().get(idx),
            self.group_alpha.get(idx),
        ) else {
            return;
        };
        let source = Pixel { c, a: f_s * q_s };
        let (out, ag) = composite_element_knockout(
            Pixel::from_premultiplied(initial),
            Pixel::from_premultiplied(accum),
            source,
            f_s,
            group_alpha,
            blend,
        );
        if let Some(px) = out.to_premultiplied()
            && let Some(slot) = self.accum.pixels_mut().get_mut(idx)
        {
            *slot = px;
        }
        if let Some(a) = self.group_alpha.get_mut(idx) {
            *a = ag;
        }
        if let Some(shape) = self.group_shape.get_mut(idx) {
            *shape = union_(*shape, f_s);
        }
    }

    /// The group's **result** as a plain pixmap: colour after §11.4.4's
    /// backdrop removal, alpha `α_gn`.
    ///
    /// Backdrop removal runs against [`Self::initial`] with `α_gn` — which
    /// is why `group_alpha` had to be a plane and not the accumulator's
    /// alpha channel. For an isolated knockout group `α_0 = 0` makes the
    /// removal the identity, exactly as §11.4.5 NOTE 2 says, with no
    /// branch.
    ///
    /// Returns an all-transparent pixmap if allocation fails, which is the
    /// same visible outcome as a group that marked nothing — the honest
    /// degradation, since the alternative is dropping the caller's whole
    /// page.
    pub(super) fn result_pixmap(&self) -> Pixmap {
        use crate::compositor::{Pixel, remove_backdrop};
        let Some(mut out) = Pixmap::new(self.accum.width(), self.accum.height()) else {
            return self.accum.clone();
        };
        let texels = self
            .group_alpha
            .iter()
            .zip(self.initial.pixels())
            .zip(self.accum.pixels())
            .zip(out.pixels_mut());
        for (((&agn, &initial), &over), dst) in texels {
            let agn = if agn <= 0.0 && self.approximated > 0 && over != initial {
                direct_write_alpha(initial.alpha(), over.alpha())
            } else {
                agn
            };
            if agn <= 0.0 {
                continue;
            }
            let initial = Pixel::from_premultiplied(initial);
            let over = Pixel::from_premultiplied(over);
            let c = remove_backdrop(over, initial, agn);
            if let Some(px) = (Pixel { c, a: agn }).to_premultiplied() {
                *dst = px;
            }
        }
        out
    }

    /// Composite this group's result onto its parent, by §11.4.4's element
    /// formula.
    pub(super) fn finish(&self, dest: &mut Pixmap, paint: LayerPaint, mask: Option<&Mask>) {
        use crate::compositor::{Pixel, composite_element};
        let blend = layer_blend(paint);
        let opacity = paint.opacity.clamp(0.0, 1.0);
        let mut result = self.result_pixmap();
        if let Some(m) = mask {
            apply_mask(&mut result, m);
        }
        for (dst, &group_px) in dest.pixels_mut().iter_mut().zip(result.pixels()) {
            let g = Pixel::from_premultiplied(group_px);
            if g.a <= 0.0 {
                continue;
            }
            let backdrop = Pixel::from_premultiplied(*dst);
            let source = Pixel {
                c: g.c,
                a: g.a * opacity,
            };
            if let Some(px) = composite_element(backdrop, source, blend).to_premultiplied() {
                *dst = px;
            }
        }
    }
}
