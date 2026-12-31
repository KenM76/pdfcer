//! Layers and transparency groups (§11.4.4–§11.4.5): `Canvas::layer`,
//! `Canvas::group` and the composite of a group's result.

use super::composite::{
    blend_leaves_backdrop_where_source_is_clear, composite_group_result,
    composite_non_isolated_group, nothing_painted_outside,
};
use super::group_pool::{self, Inked};
use super::*;

impl Canvas<'_> {
    /// Draw a sub-drawing into its own buffer and composite the result as
    /// **one object**.
    ///
    /// `f` is handed a nested canvas of the same device size. The nested
    /// drawing starts fully **transparent** — which is §11.4.7's isolated
    /// backdrop, and is also what an annotation's `/CA` composite needs
    /// (a white scratch would composite an opaque rectangle over the
    /// page).
    ///
    /// # Returns
    ///
    /// `Some(f(..))` when the layer ran. `None` when the layer **could not
    /// be started at all**, in which case `f` was *never called* and the
    /// caller must decide what to do instead — `do_form` falls back to
    /// painting inline and counts the group as flattened; an annotation's
    /// `/CA` path reports a degenerate placement and paints nothing. Those
    /// two fallbacks differ, which is exactly why this returns "did not
    /// start" rather than performing a fallback of its own choosing.
    pub(crate) fn layer<R>(
        &mut self,
        paint: LayerPaint,
        f: impl FnOnce(&mut Canvas<'_>) -> R,
    ) -> Option<R> {
        match self {
            Self::Knockout(k) => {
                // A child of a knockout group is ONE element, and its own
                // buffer is where the recursion bottoms out. Rendering it
                // into a transparent buffer is exact whenever its interior
                // composites `Normal` (§11.4.4 NOTE 5) — which is what an
                // annotation's `/CA` layer always is, and what a group
                // element usually is — and its result is then accumulated
                // by §11.4.8's own formula rather than painted over.
                let mut buf = Pixmap::new(k.accum.width(), k.accum.height())?;
                let result = {
                    let mut sub = Canvas::Paint(&mut buf);
                    f(&mut sub)
                };
                let blend = layer_blend(paint);
                k.element_from_pixmap(&buf, paint.opacity.clamp(0.0, 1.0), blend);
                Some(result)
            }
            Self::Cmyk(b) => {
                // A layer on a subtractive page gets a subtractive layer.
                // No conversion happens at this boundary in either
                // direction, which is the point: content inside a layer
                // and identical content outside it must reach the page as
                // the same ink.
                let mut child = b.take_child()?;
                let result = {
                    let mut sub = Canvas::Cmyk(&mut child);
                    f(&mut sub)
                };
                let blend = layer_blend(paint);
                b.composite_buffer(&child, paint.opacity.clamp(0.0, 1.0), blend);
                b.give_back_child(child);
                Some(result)
            }
            Self::Paint(p) => layer_paint(p, paint, f),
            Self::Record(r) => layer_record(r, paint, f),
        }
    }

    /// Draw a **transparency group** and composite its result per
    /// ISO 32000-1 §11.4.4 — including the initial backdrop a
    /// **non-isolated** group's elements are entitled to see.
    ///
    /// # Why this is not [`Canvas::layer`]
    ///
    /// [`Canvas::layer`] models *"composite this sub-drawing as one
    /// object"*, which is exactly right for an annotation's `/CA` and for
    /// an **isolated** group — both start from a fully transparent buffer,
    /// because that is what §11.4.5 says an isolated group's initial
    /// backdrop *is*.
    ///
    /// A **non-isolated** group is a different computation, and §11.4.4
    /// NOTE 2 gives the reason in one sentence: *"The elements of a group
    /// are composited onto a backdrop that includes the group's initial
    /// backdrop. This is done to achieve the correct effects of the blend
    /// modes, most of which are dependent on both the backdrop and source
    /// colours being blended."* Painting such a group into a transparent
    /// buffer hands every interior blend a backdrop of **nothing**, and
    /// `B(nothing, C_s)` degenerates to `C_s` — which is why suite's
    /// `PCS3_161` renders as a grid of saturated primaries.
    ///
    /// # The two runs, and why the second is conditional
    ///
    /// The standard's model needs two per-pixel quantities the group's own
    /// buffer cannot both hold (`iso32000__s__11.4.md` §8): `C_n`, the
    /// colour accumulated **over** the backdrop, and `α_gn`, the group's
    /// own alpha **excluding** it. A `tiny_skia::Pixmap` has one alpha
    /// channel.
    ///
    /// So the contents are run twice:
    ///
    /// | run | initial buffer | what it yields |
    /// |---|---|---|
    /// | 1 | transparent | `α_gn` — and `C` itself, when it is exact |
    /// | 2 | a copy of the backdrop | `C_n` |
    ///
    /// **Run 2 is skipped whenever run 1's answer is already exact**, and
    /// that is not a heuristic — it is §11.4.4 NOTE 5's own condition. With
    /// every interior element compositing `Normal`, the backdrop's
    /// contribution to `C_n` is precisely what backdrop removal takes back
    /// out, so `C = C_iso` identically. The closure therefore reports
    /// whether its contents blended against anything, and only a group that
    /// did pays for a second walk. On ordinary documents — where a `/BM`
    /// other than `/Normal` is rare — this costs nothing at all.
    ///
    /// It is also skipped when the backdrop is **empty**: `α_0 = 0`
    /// everywhere makes the group isolated by §11.4.5's own substitution,
    /// with no branch needed.
    ///
    /// # Arguments
    ///
    /// * `paint` — the outer state at the `Do`: constant alpha, blend mode,
    ///   and a non-separable mode if the state carries one. §11.4.5: these
    ///   apply to the group's **result**, never to its contents.
    /// * `isolated` — the group's `/I` flag (Table 147). Expressed
    ///   downstream entirely as `α_0 = 0`, which is the whole of the
    ///   normative change §11.4.5 makes.
    /// * `f` — runs the group's content stream into the canvas it is
    ///   handed, and returns `(result, backdrop_dependent)`. It may be
    ///   called **twice**; the second call's `result` is discarded, so a
    ///   caller accumulating diagnostics must merge only the returned one.
    ///
    /// # Returns
    ///
    /// `None` when the buffer could not be allocated at all, with the same
    /// contract [`Canvas::layer`] has: `f` was never called and the caller
    /// decides what to do instead.
    pub(crate) fn group<R>(
        &mut self,
        paint: LayerPaint,
        isolated: bool,
        knockout: bool,
        mask: Option<&Mask>,
        bounds: Option<tiny_skia::IntRect>,
        f: impl FnMut(&mut Canvas<'_>) -> (R, bool),
    ) -> Option<GroupOutcome<R>> {
        // §11.4.6 is orthogonal to §11.4.5 — *"isolated and knockout are
        // independent attributes"* — so knockout is dispatched first and
        // `isolated` is carried into it as the initial backdrop's identity
        // rather than as a second branch.
        // A subtractive canvas takes its own knockout path, with a native
        // subtractive accumulator, so §11.4.6 and §11.3.4 both hold.
        if knockout && matches!(self, Self::Cmyk(_)) {
            return self.knockout_group_cmyk(paint, isolated, mask, f);
        }
        if knockout && !matches!(self, Self::Record(_)) {
            return self.knockout_group(paint, isolated, mask, f);
        }
        // `bounds` is consumed by the `Paint` arm alone. The knockout and
        // subtractive paths composite through `crate::compositor` and
        // `CmykBuffer`, not through `draw_pixmap`, so the cost this bounds is
        // not on those routes -- and narrowing a path whose arithmetic has
        // not been measured would be the same guess this Pass exists to stop
        // making.
        match self {
            Self::Cmyk(b) => group_cmyk(b, paint, isolated, knockout, mask, f),
            Self::Paint(p) => group_paint(p, paint, isolated, mask, bounds, f),
            Self::Knockout(k) => group_in_knockout(k, paint, isolated, mask, f),
            Self::Record(r) => group_record(r, paint, isolated, knockout, mask, f),
        }
    }
}

/// The paint-mode arm of [`Canvas::layer`].
fn layer_paint<R>(
    p: &mut Pixmap,
    paint: LayerPaint,
    f: impl FnOnce(&mut Canvas<'_>) -> R,
) -> Option<R> {
    // Same size as the parent, deliberately, and not the
    // sub-drawing's bounding box: the contents are drawn under
    // the SAME CTM as the parent, so a smaller buffer would
    // need a translation threaded through every paint site and
    // every clip mask. Page-sized costs ~4 bytes per pixel per
    // nesting level and needs no coordinate change at all.
    let mut buf = Pixmap::new(p.width(), p.height())?;
    let result = {
        let mut sub = Canvas::Paint(&mut buf);
        f(&mut sub)
    };
    if let Some(mode) = paint.nonseparable {
        // §11.4.5's composite, through Table 137, per pixel.
        //
        // `draw_pixmap` cannot carry these four — that is the
        // whole of decision 066 — so the group's RESULT is
        // blended here instead. This is the case suite's
        // `Transp_Basic_BM` patches are made of: every one of
        // their non-separable modes sits at a group `Do`, not at
        // a paint, so without this the feature reaches no suite
        // pixel at all.
        crate::blend_nonsep::composite_layer(p, &buf, mode, paint.opacity.clamp(0.0, 1.0));
    } else {
        p.draw_pixmap(
            0,
            0,
            buf.as_ref(),
            &PixmapPaint {
                opacity: paint.opacity.clamp(0.0, 1.0),
                blend_mode: paint.blend,
                quality: FilterQuality::Nearest,
            },
            Transform::identity(),
            // No mask: the contents were already clipped while
            // being drawn, so re-applying the clip here would
            // double-multiply its anti-aliased edge and darken
            // every clipped boundary by one pass.
            None,
        );
    }
    Some(result)
}

/// The recording arm of [`Canvas::layer`].
fn layer_record<R>(
    r: &mut Recorder,
    paint: LayerPaint,
    f: impl FnOnce(&mut Canvas<'_>) -> R,
) -> Option<R> {
    // A recorded layer is a frame on the op stack: everything
    // `f` draws lands in it, and popping turns it into one
    // `Op::Layer` in the parent. No buffer is allocated,
    // because no pixels exist yet — which is also why this
    // branch cannot fail the way the paint branch can.
    // Export mode: anything painted into the scratch before
    // this layer belongs to the PARENT frame, and anything
    // painted inside it belongs to the layer -- so the
    // scratch is harvested at both boundaries.
    r.harvest();
    r.frames.push(Vec::new());
    let result = {
        let mut sub = Canvas::Record(r);
        f(&mut sub)
    };
    r.harvest();
    let ops = r.frames.pop().unwrap_or_default();
    r.push(Op::Layer {
        paint,
        ops,
        mask: None,
        isolated: true,
        knockout: false,
    });
    Some(result)
}

/// The colorant-buffer arm of [`Canvas::group`] (`Pass 97.1g`).
fn group_cmyk<R>(
    b: &mut crate::cmyk_buffer::CmykBuffer,
    paint: LayerPaint,
    isolated: bool,
    knockout: bool,
    mask: Option<&Mask>,
    mut f: impl FnMut(&mut Canvas<'_>) -> (R, bool),
) -> Option<GroupOutcome<R>> {
    // THE SECOND CONTENT WALK, `Pass 97.1g`.
    //
    // The backdrop is COPIED: parent and child hold the same planes in
    // the same space.
    //
    // Structure below is a deliberate PORT of the `Paint` arm,
    // line for line, so the two paths stay legibly the same
    // computation in two spaces (§11.4.4 is one clause, not two).
    let blend = layer_blend(paint);
    let opacity = paint.opacity.clamp(0.0, 1.0);

    // Run 1: transparent start. Its alpha is `α_gn`.
    let mut iso = b.take_child()?;
    let (result, backdrop_dependent) = {
        let mut sub = Canvas::Cmyk(&mut iso);
        f(&mut sub)
    };
    // The group's own bridge tallies ride along: a child
    // buffer's bridged pixels and bridged sub-groups are the
    // parent page's too, and dropping them here would make a
    // page composited entirely out of bridged images report
    // zero bridging.
    b.absorb_counters(&iso);

    // §11.4.5's substitution, applied as a test rather than a
    // branch -- the same three-way test the `Paint` arm uses,
    // and for the same reasons. A backdrop that is transparent
    // everywhere IS an isolated group's backdrop, so there is
    // nothing to run twice and nothing to remove.
    let backdrop_present = b.backdrop_present();
    if isolated || !backdrop_dependent || !backdrop_present {
        composite_isolated_cmyk(b, iso, mask, opacity, blend);
        return Some(GroupOutcome {
            result,
            backdrop_rerun: false,
            // A knockout group reaching here has lost its
            // knockout semantics along with its blending
            // space; reported through the channel that already
            // means exactly that.
            knockout_approximated: usize::from(knockout),
        });
    }

    group_cmyk_rerun(b, iso, result, knockout, mask, opacity, blend, f)
}

/// The paint-mode arm of [`Canvas::group`].
///
/// # Cost
///
/// The backdrop scan is lazy: `||` short-circuits, so the page-wide scan
/// runs only for a non-isolated group whose interior blends (about 4% of
/// the time on the measured pages, not an order of magnitude).
///
/// The buffer comes from [`group_pool`] and goes back to it cleared, and
/// the composite covers only the ink the group painted, so a group that
/// paints a few pixels costs one read of a warm page-sized buffer rather
/// than a fresh allocation and a page-wide `draw_pixmap`.
fn group_paint<R>(
    p: &mut Pixmap,
    paint: LayerPaint,
    isolated: bool,
    mask: Option<&Mask>,
    bounds: Option<tiny_skia::IntRect>,
    mut f: impl FnMut(&mut Canvas<'_>) -> (R, bool),
) -> Option<GroupOutcome<R>> {
    let mut iso = group_pool::take(p.width(), p.height())?;
    let (result, backdrop_dependent) = {
        let mut sub = Canvas::Paint(&mut iso);
        f(&mut sub)
    };
    // THE CLAIM `bounds` MAKES, CHECKED RATHER THAN TRUSTED.
    //
    // Everything below relies on the group having painted
    // nothing outside `bounds`. That is sound by §8.10.1 -- the
    // form's `/BBox` is a clip on its contents -- but "sound by
    // the spec" is how content disappears from a raster when some
    // other path forgets to apply the clip, and a composite
    // narrowed on a wrong rectangle fails SILENTLY: the pixels
    // are simply never carried across, on one file, with no error
    // anywhere.
    //
    // So it is asserted in debug and test builds, where the whole
    // 409-test render suite and the 364-fixture sweep run. In
    // release it compiles to nothing and the spec argument
    // stands on its own.
    debug_assert!(
        nothing_painted_outside(&iso, bounds),
        "a transparency group painted outside the bounds its \
         composite was about to be narrowed to -- the /BBox clip \
         (§8.10.1) did not hold, and narrowing would silently \
         drop those pixels"
    );
    // §11.4.5's substitution, applied as a test rather than a
    // branch: a backdrop that is transparent everywhere IS an
    // isolated group's backdrop, so there is nothing to run
    // twice and nothing to remove.
    if isolated || !backdrop_dependent || !p.pixels().iter().any(|px| px.alpha() > 0) {
        // Narrowed to the ink actually painted, which lies inside `bounds`
        // whenever the claim above holds. Where nothing was painted every
        // pixel is `αs = 0`, and the composite would return the backdrop.
        let inked = Inked::new(iso);
        match inked.extent {
            Some(ink) => composite_group_result(p, &inked.pixmap, paint, mask, Some(ink)),
            None if blend_leaves_backdrop_where_source_is_clear(paint.blend) => {}
            None => composite_group_result(p, &inked.pixmap, paint, mask, bounds),
        }
        inked.recycle();
        return Some(GroupOutcome {
            result,
            backdrop_rerun: false,
            knockout_approximated: 0,
        });
    }
    // Run 2: the same content stream, over the group's own
    // initial backdrop. `p` is untouched until the composite
    // below, so it is the frozen backdrop the removal needs.
    let mut nis = (*p).clone();
    {
        let mut sub = Canvas::Paint(&mut nis);
        let _ = f(&mut sub);
    }
    composite_non_isolated_group(p, &iso, &nis, paint, mask);
    Some(GroupOutcome {
        result,
        backdrop_rerun: true,
        knockout_approximated: 0,
    })
}

/// [`Canvas::group`] inside a knockout group: the group is one element.
fn group_in_knockout<R>(
    k: &mut KnockoutTarget,
    paint: LayerPaint,
    isolated: bool,
    mask: Option<&Mask>,
    mut f: impl FnMut(&mut Canvas<'_>) -> (R, bool),
) -> Option<GroupOutcome<R>> {
    // §11.4.6 NOTE 6 / §11.6.6 — THE NESTING TRAP, and it is
    // the one an implementation reaches for the wrong buffer
    // on: *"When a non-isolated group is nested within a
    // knockout group, the initial backdrop of the inner group
    // is the same as that of the outer group; it is not the
    // immediate backdrop of the inner group."*
    //
    // So the child is handed `initial`, NOT `accum`. Handing
    // it the accumulator is what a "just pass the current
    // buffer down" implementation does, and it is wrong in a
    // way that only shows where a knockout group has more than
    // one overlapping child — i.e. exactly where knockout is
    // the feature under test.
    let mut iso = Pixmap::new(k.accum.width(), k.accum.height())?;
    let (result, backdrop_dependent) = {
        let mut sub = Canvas::Paint(&mut iso);
        f(&mut sub)
    };
    if let Some(m) = mask {
        apply_mask(&mut iso, m);
    }
    let blend = layer_blend(paint);
    let opacity = paint.opacity.clamp(0.0, 1.0);
    let initial_present = k.initial.pixels().iter().any(|px| px.alpha() > 0);
    if isolated || !backdrop_dependent || !initial_present {
        k.element_from_pixmap(&iso, opacity, blend);
        return Some(GroupOutcome {
            result,
            backdrop_rerun: false,
            knockout_approximated: 0,
        });
    }
    let mut nis = k.initial.clone();
    {
        let mut sub = Canvas::Paint(&mut nis);
        let _ = f(&mut sub);
    }
    k.element_from_non_isolated(&iso, &nis, opacity, blend);
    Some(GroupOutcome {
        result,
        backdrop_rerun: true,
        knockout_approximated: 0,
    })
}

/// The recording arm of [`Canvas::group`].
fn group_record<R>(
    r: &mut Recorder,
    paint: LayerPaint,
    isolated: bool,
    knockout: bool,
    mask: Option<&Mask>,
    mut f: impl FnMut(&mut Canvas<'_>) -> (R, bool),
) -> Option<GroupOutcome<R>> {
    r.harvest();
    r.frames.push(Vec::new());
    let (result, backdrop_dependent) = {
        let mut sub = Canvas::Record(r);
        f(&mut sub)
    };
    r.harvest();
    let ops = r.frames.pop().unwrap_or_default();
    // §11.4.5's mask is a device-sized buffer built for
    // THIS viewport. In CACHE mode a replay at another scale
    // would apply it at the wrong resolution, so the page is
    // refused by name rather than replayed as a plausible
    // wrong picture. In EXPORT mode (`Pass 248.1`) the
    // recording is consumed at exactly this scale, so the
    // mask is valid and travels WITH the layer; `poison`
    // there only counts it (`ExportTally::soft_masks_kept`).
    let kept_mask = match mask {
        Some(m) if r.export.is_some() => {
            Some(r.registered_mask(m).unwrap_or_else(|| Arc::new(m.clone())))
        }
        _ => None,
    };
    r.push(Op::Layer {
        paint,
        ops,
        mask: kept_mask,
        isolated,
        knockout,
    });
    // Cache mode only: export mode counted the mask at the `gs`
    // site (`ExportTally::soft_masks_kept`), where every soft
    // mask is seen once whether a group or an object wears it.
    if mask.is_some() && r.export.is_none() {
        r.poison(PoisonReason::SoftMask);
    }
    if !isolated && backdrop_dependent {
        // Replay would give the isolated approximation. Refuse
        // the recording by name rather than keep a plausible
        // wrong one — the same contract every other
        // destination-reading operator here has.
        r.poison(PoisonReason::NonIsolatedGroup);
    }
    Some(GroupOutcome {
        result,
        backdrop_rerun: false,
        knockout_approximated: 0,
    })
}

/// Run 2 of [`group_cmyk`]: the contents again over the group's own initial
/// backdrop, then §11.4.4's backdrop removal.
#[allow(clippy::too_many_arguments)] // run 1's state, handed over whole
fn group_cmyk_rerun<R>(
    b: &mut crate::cmyk_buffer::CmykBuffer,
    iso: crate::cmyk_buffer::CmykBuffer,
    result: R,
    knockout: bool,
    mask: Option<&Mask>,
    opacity: f32,
    blend: crate::compositor::Blend,
    mut f: impl FnMut(&mut Canvas<'_>) -> (R, bool),
) -> Option<GroupOutcome<R>> {
    // Run 2: the same content stream over the group's own
    // initial backdrop. `b` is untouched until the merge
    // below, so it still holds the frozen backdrop both the
    // copy and the removal need.
    //
    // ALLOCATION FAILURE FALLS BACK, IT DOES NOT DROP THE
    // GROUP. `child_from_backdrop` returns `None` on the same
    // condition `take_child` does, and a page that cannot
    // afford one more buffer should still get the isolated
    // approximation it used to get -- counted, so the
    // disclosure stays honest about which one it got.
    let Some(mut nis) = b.child_from_backdrop() else {
        b.note_group_approximated();
        composite_isolated_cmyk(b, iso, mask, opacity, blend);
        return Some(GroupOutcome {
            result,
            backdrop_rerun: false,
            knockout_approximated: usize::from(knockout),
        });
    };
    {
        let mut sub = Canvas::Cmyk(&mut nis);
        let _ = f(&mut sub);
    }
    // Run 2's counters are DELIBERATELY NOT absorbed. They are
    // the same content walked a second time, and adding them
    // would double every bridged-pixel and sub-group tally on
    // exactly the pages this Pass improves -- a disclosure
    // number that gets worse because the renderer got better
    // is worse than no number.
    //
    // The mask is passed INTO the merge rather than applied to
    // a buffer first: §11.4.4's removal divides by the UNMASKED
    // `α_gn`. See `composite_non_isolated`.
    b.composite_non_isolated(&iso, &nis, opacity, blend, mask.map(Mask::data));
    // ONE buffer is handed back, not two, and it is the
    // cheaper one to clear. `give_back_child` keeps a SINGLE
    // spare, so returning both would clear `nis` -- whose dirty
    // rectangle spans the whole backdrop it was seeded from --
    // and then immediately drop it to make room for `iso`,
    // whose rectangle is only the group's own marks. Paying the
    // larger clear for a buffer about to be freed is pure loss.
    drop(nis);
    b.give_back_child(iso);
    Some(GroupOutcome {
        result,
        backdrop_rerun: true,
        knockout_approximated: usize::from(knockout),
    })
}

/// Composite a group's isolated result into its parent and return the
/// buffer to the parent's spare slot.
fn composite_isolated_cmyk(
    b: &mut crate::cmyk_buffer::CmykBuffer,
    mut iso: crate::cmyk_buffer::CmykBuffer,
    mask: Option<&Mask>,
    opacity: f32,
    blend: crate::compositor::Blend,
) {
    if let Some(m) = mask {
        iso.apply_mask(m);
    }
    b.composite_buffer(&iso, opacity, blend);
    b.give_back_child(iso);
}
