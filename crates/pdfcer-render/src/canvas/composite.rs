//! Compositing a finished group's result into its parent pixmap (§11.4.4).

use super::*;

/// Does this blend mode return the backdrop unchanged where the source is
/// fully transparent?
///
/// True for all sixteen of ISO 32000-1 Table 136's modes, which is every mode
/// this crate constructs: each is `B(Cb, Cs)` composited with source-over
/// alpha, and the union formula collapses to `Cb` at `αs = 0`.
///
/// It is a MATCH rather than a `true`, because `tiny_skia` also has the
/// destructive Porter-Duff modes. `Clear` zeroes the destination, `Source`
/// replaces it, `DestinationIn` erases it where the source is transparent --
/// for any of those, skipping the pixels outside a group's bounds changes the
/// raster. None is reachable from a PDF `/BM`; this function is what makes
/// that a checked fact rather than a comment.
pub(super) const fn blend_leaves_backdrop_where_source_is_clear(mode: BlendMode) -> bool {
    matches!(
        mode,
        BlendMode::SourceOver
            | BlendMode::Multiply
            | BlendMode::Screen
            | BlendMode::Overlay
            | BlendMode::Darken
            | BlendMode::Lighten
            | BlendMode::ColorDodge
            | BlendMode::ColorBurn
            | BlendMode::HardLight
            | BlendMode::SoftLight
            | BlendMode::Difference
            | BlendMode::Exclusion
            | BlendMode::Hue
            | BlendMode::Saturation
            | BlendMode::Color
            | BlendMode::Luminosity
    )
}

/// Is every pixel of `group` OUTSIDE `bounds` fully transparent?
///
/// The premise `composite_group_result`'s narrowed path rests on, written as
/// a predicate so `debug_assert!` can check it on every render the test suite
/// performs. `None` bounds means nothing was promised, so nothing is owed.
///
/// Cost is `O(page)`, which is why it is behind `debug_assert!` and not in
/// the release path -- it is more expensive than the work it is guarding.
#[cfg(debug_assertions)]
pub(super) fn nothing_painted_outside(group: &Pixmap, bounds: Option<tiny_skia::IntRect>) -> bool {
    let Some(b) = bounds else {
        return true;
    };
    let (w, h) = (group.width(), group.height());
    let (x0, y0) = (b.x().max(0) as u32, b.y().max(0) as u32);
    let (x1, y1) = (b.right().max(0) as u32, b.bottom().max(0) as u32);
    let px = group.pixels();
    (0..h).all(|y| {
        let row = (y * w) as usize;
        (0..w).all(|x| {
            let inside = x >= x0 && x < x1.min(w) && y >= y0 && y < y1.min(h);
            inside || px.get(row + x as usize).is_none_or(|p| p.alpha() == 0)
        })
    })
}

/// The release stand-in: the claim is not checked, and the spec argument in
/// `composite_group_result` is what carries it.
#[cfg(not(debug_assertions))]
pub(super) const fn nothing_painted_outside(
    _group: &Pixmap,
    _bounds: Option<tiny_skia::IntRect>,
) -> bool {
    true
}

/// The smallest rectangle inside `bounds` (the whole of `group` when
/// `None`) holding every pixel of `group` with non-zero alpha, or `None`
/// when there is none.
///
/// Outside it the group's alpha is zero, which is the premise
/// `composite_group_result`'s narrowed path rests on, so a group whose
/// `/BBox` spans the page but paints a few pixels composites over those
/// pixels only. One read of the buffer.
pub(super) fn painted_extent(
    group: &Pixmap,
    bounds: Option<tiny_skia::IntRect>,
) -> Option<tiny_skia::IntRect> {
    let (w, h) = (group.width() as usize, group.height() as usize);
    let (x0, y0, x1, y1) = match bounds {
        Some(b) => (
            usize::try_from(b.x().max(0)).ok()?,
            usize::try_from(b.y().max(0)).ok()?,
            usize::try_from(b.right().max(0)).ok()?.min(w),
            usize::try_from(b.bottom().max(0)).ok()?.min(h),
        ),
        None => (0, 0, w, h),
    };
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let px = group.pixels();
    let row = |y: usize| px.get(y * w + x0..y * w + x1).unwrap_or(&[]);
    // Premultiplied, so a pixel with zero alpha is four zero bytes, and a
    // row is blank exactly when its bytes OR to zero; folded in blocks so
    // the scan vectorises.
    let data = group.data();
    let inked = |y: usize| {
        let bytes = data.get((y * w + x0) * 4..(y * w + x1) * 4).unwrap_or(&[]);
        let (blocks, rest) = bytes.as_chunks::<64>();
        rest.iter().fold(0, |a, &b| a | b) != 0
            || blocks.iter().any(|c| c.iter().fold(0, |a, &b| a | b) != 0)
    };
    let top = (y0..y1).find(|&y| inked(y))?;
    let bottom = (top..y1).rev().find(|&y| inked(y))?;
    let (mut left, mut right) = (x1, x0);
    for y in top..=bottom {
        let r = row(y);
        if let Some(i) = r.iter().position(|p| p.alpha() != 0) {
            left = left.min(x0 + i);
        }
        if let Some(i) = r.iter().rposition(|p| p.alpha() != 0) {
            right = right.max(x0 + i + 1);
        }
    }
    let side = |v: usize| u32::try_from(v).ok();
    tiny_skia::IntRect::from_xywh(
        i32::try_from(left).ok()?,
        i32::try_from(top).ok()?,
        side(right - left)?,
        side(bottom + 1 - top)?,
    )
}

/// Composite an **isolated** group's result — the path this crate has
/// always taken, kept byte-for-byte.
///
/// # Why this is not routed through `crate::compositor` too
///
/// Because it does not need to be, and routing it would move every
/// anti-aliased edge in the corpus by a quantisation step. `tiny_skia`'s
/// `draw_pixmap` already computes §11.4.4's formula for the isolated case
/// in 8-bit premultiplied arithmetic; pdfcer's `f32` version is the same
/// function with different rounding. The new arithmetic is therefore
/// confined to the case that is currently **wrong**, which keeps the
/// pdfium parity gate a signal about correctness rather than about
/// rounding.
///
/// # Why the narrowed path exists: this call is 95% of a group-heavy render
///
/// `draw_pixmap` below blends the WHOLE page for every transparency
/// group. Probed on the operator's Toronto street map at 1x -- 6,174
/// groups on a 1224 x 792 page -- by returning early from this function
/// and timing the rest: the whole render took 54.94 s, 2.33 s with this
/// composite skipped, and 53.18 s with the per-group allocation pooled
/// instead. The composite is **52.6 of 54.9 seconds**; the allocation is 1.8.
///
/// # Why this is exact, and where it declines to be
///
/// Outside the group's `/BBox` (§8.10.1 makes it a clip) the group buffer
/// is untouched, so its alpha is zero there. Every blend mode this crate
/// can produce is one of PDF Table 136's sixteen, and all sixteen
/// composite as `B(Cb,Cs)` under source-over alpha -- at `αs = 0` each
/// returns the backdrop unchanged. Blending those pixels is therefore
/// arithmetic whose answer is already in `dest`.
///
/// The mode is matched EXPLICITLY rather than assumed, and an unlisted
/// one falls through to the full path. `tiny_skia` also offers the
/// destructive Porter-Duff modes -- `Clear`, `Source`, `DestinationIn` --
/// for which a transparent source does NOT leave the backdrop alone, and
/// they would corrupt every pixel outside the rectangle. None is reachable
/// today; the match is what keeps that true if one ever is.
///
/// A soft mask or a non-separable mode also takes the full path: both are
/// applied through a page-sized buffer here, and re-deriving them against
/// an offset rectangle is a second piece of arithmetic to get wrong for a
/// case neither common nor measured.
pub(super) fn composite_group_result(
    dest: &mut Pixmap,
    group: &Pixmap,
    paint: LayerPaint,
    mask: Option<&Mask>,
    bounds: Option<tiny_skia::IntRect>,
) {
    let size = (dest.width(), dest.height());
    if paint.blend == BlendMode::SourceOver
        && paint.nonseparable.is_none()
        && (group.width(), group.height()) == size
        && mask.is_none_or(|m| (m.width(), m.height()) == size)
    {
        crate::exact_over::composite(dest, group, mask, bounds, paint.opacity.clamp(0.0, 1.0));
        return;
    }
    if mask.is_none()
        && paint.nonseparable.is_none()
        && blend_leaves_backdrop_where_source_is_clear(paint.blend)
        && let Some(b) = bounds
        && u64::from(b.width()) * u64::from(b.height()) * 2
            < u64::from(dest.width()) * u64::from(dest.height())
        && let Some(small) = group.clone_rect(b)
    {
        // The `* 2 <` above is the break-even guard: `clone_rect` copies the
        // rectangle, so a group covering most of the page would pay a copy to
        // save nothing. A page-filling group takes the path it always took.
        dest.draw_pixmap(
            b.x(),
            b.y(),
            small.as_ref(),
            &PixmapPaint {
                opacity: paint.opacity.clamp(0.0, 1.0),
                blend_mode: paint.blend,
                quality: FilterQuality::Nearest,
            },
            Transform::identity(),
            None,
        );
        return;
    }
    // §11.4.5 — the mask applies to the group's RESULT. Applied to a copy
    // rather than in place because `group` is also run 1's `α_gn` source
    // for the non-isolated path, and mutating it there would silently
    // change what backdrop removal divides by.
    let masked;
    let group = if let Some(m) = mask {
        let mut g = group.clone();
        apply_mask(&mut g, m);
        masked = g;
        &masked
    } else {
        group
    };
    if let Some(mode) = paint.nonseparable {
        crate::blend_nonsep::composite_layer(dest, group, mode, paint.opacity.clamp(0.0, 1.0));
    } else {
        dest.draw_pixmap(
            0,
            0,
            group.as_ref(),
            &PixmapPaint {
                opacity: paint.opacity.clamp(0.0, 1.0),
                blend_mode: paint.blend,
                quality: FilterQuality::Nearest,
            },
            Transform::identity(),
            // No mask: the contents were already clipped while being
            // drawn, so re-applying the clip here would double-multiply
            // its anti-aliased edge.
            None,
        );
    }
}

/// Composite a **non-isolated** group's result: §11.4.4's backdrop removal,
/// then §11.4.4's element formula, both in `f32`.
///
/// * `dest` — on entry the frozen initial backdrop; on exit the composited
///   result.
/// * `iso` — run 1's buffer. Only its **alpha** is read, and it is `α_gn`:
///   the group's own accumulated alpha, excluding the backdrop.
/// * `nis` — run 2's buffer: the group's colour accumulated **over** that
///   backdrop.
///
/// # Why `f32` here is not fastidiousness
///
/// Backdrop removal contains a single `1/α_gn`, which amplifies whatever
/// error its input carries by that factor. At `α_gn = 0.02` a half-level
/// 8-bit error becomes 25 levels — visible, and exactly the magnitude the
/// suite transparency panels trap on. The *inputs* are still 8-bit (the
/// elements were rasterised by `tiny_skia` into a `Pixmap`), and that
/// remaining quantisation is a documented shortfall of this stage rather
/// than a solved problem: `Pass 97.1`'s colorant buffer is where the
/// accumulation itself becomes `f32`.
pub(super) fn composite_non_isolated_group(
    dest: &mut Pixmap,
    iso: &Pixmap,
    nis: &Pixmap,
    paint: LayerPaint,
    mask: Option<&Mask>,
) {
    use crate::compositor::{Pixel, composite_element, remove_backdrop};

    let blend = layer_blend(paint);
    let opacity = paint.opacity.clamp(0.0, 1.0);
    let mask = mask.map(Mask::data);
    let texels = dest
        .pixels_mut()
        .iter_mut()
        .zip(iso.pixels())
        .zip(nis.pixels())
        .enumerate();
    for (idx, ((dst, iso_px), &nis_px)) in texels {
        // The group's OWN alpha. Zero means the group marked nothing here,
        // and §11.4.4's result is then unreachable whatever its colour:
        // leave the backdrop alone.
        let agn = f32::from(iso_px.alpha()) / 255.0;
        if agn <= 0.0 {
            continue;
        }
        let backdrop = Pixel::from_premultiplied(*dst);
        let over = Pixel::from_premultiplied(nis_px);
        // The removal divides by the UNMASKED `α_gn`. The mask is not
        // part of the group's own accumulation — §11.4.5 applies it to the
        // finished result — so masking before the removal would divide by
        // the wrong number and shift the colour, not just the alpha.
        let c = remove_backdrop(over, backdrop, agn);
        // §11.4.5: the constant alpha at the `Do`, and the soft mask,
        // multiply the group's own alpha to give the source alpha of the
        // group-as-element. §11.6.4.1: under the default `/AIS false` the
        // mask value is an OPACITY (`q_m`), which is why it multiplies
        // alpha here rather than shape.
        let m = mask.map_or(1.0, |d| d.get(idx).map_or(1.0, |v| f32::from(*v) / 255.0));
        let source = Pixel {
            c,
            a: agn * opacity * m,
        };
        if let Some(px) = composite_element(backdrop, source, blend).to_premultiplied() {
            *dst = px;
        }
    }
}
