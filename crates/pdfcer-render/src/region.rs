//! Region and device geometry: how a user-space region maps onto a page's
//! device grid.

use super::*;

/// Map a user-space region onto the page's device grid: the raster size it
/// needs, and the device-space origin its top-left corner sits at.
///
/// Returns `None` when the mapping is not finite — a degenerate or
/// non-invertible page CTM — which the caller reports as a bad raster size
/// rather than guessing at a rectangle.
///
/// # Why the four corners are mapped rather than two opposite points
///
/// Because `/Rotate` 90/270 swaps the axes. A two-point mapping is correct
/// for the unrotated case and silently **transposed** for the odd
/// quarter-turns — the kind of bug that only shows up on landscape scans.
///
/// # Why the origin floors and the extent ceils
///
/// So the requested region is fully **covered** rather than cropped by up
/// to a pixel on each edge. A tiled caller that lost a sub-pixel per tile
/// would show seams along every tile boundary.
///
/// # Why this is a shared function and not two similar blocks
///
/// [`display_list::DisplayList::replay_region`] must land on **exactly**
/// the same rectangle a fresh region render lands on, or "byte-identical to
/// a fresh render" would be a claim about two different rasters. A second
/// implementation of this arithmetic is a second place for the `/Rotate`
/// axis swap or the floor/ceil convention to drift, and the drift would
/// surface as a one-pixel offset that looks like a rounding bug rather than
/// like a duplicated rule.
#[must_use]
pub fn region_device_geometry(
    page_ctm: Transform,
    region: pdfcer_model::page_tree::Rect,
) -> Option<(u32, u32, f32, f32)> {
    #[allow(clippy::cast_possible_truncation)]
    let corners = [
        (region.llx as f32, region.lly as f32),
        (region.urx as f32, region.lly as f32),
        (region.urx as f32, region.ury as f32),
        (region.llx as f32, region.ury as f32),
    ];
    let mapped: Vec<(f32, f32)> = corners
        .iter()
        .map(|&(x, y)| {
            let mut p = [tiny_skia::Point::from_xy(x, y)];
            page_ctm.map_points(&mut p);
            (p[0].x, p[0].y)
        })
        .collect();
    let min_x = mapped.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let max_x = mapped.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
    let min_y = mapped.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let max_y = mapped.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    if !min_x.is_finite() || !min_y.is_finite() {
        return None;
    }
    let x0 = min_x.floor();
    let y0 = min_y.floor();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let w = (max_x.ceil() - x0).max(0.0) as u32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let h = (max_y.ceil() - y0).max(0.0) as u32;
    Some((w, h, x0, y0))
}

/// Whole device pixels from the page raster's top-left to region `g`'s, for
/// `device_clip::with_lattice_anchor`; zero when it is not a whole pixel.
pub(crate) fn region_lattice_anchor(
    crop: pdfcer_model::page_tree::Rect,
    rotate: u16,
    scale: f32,
    g: &RegionGeometry,
) -> (f64, f64) {
    region_base_geometry_of(crop, rotate, scale, crop).map_or((0.0, 0.0), |p| {
        device_clip::lattice_anchor((g.x0 - p.x0, g.y0 - p.y0))
    })
}

/// The device pixmap size and base CTM for a **region** of a page, with
/// every intermediate computed in `f64`.
///
/// # Why this exists rather than composing two `Transform`s
///
/// [`region_device_geometry`] maps the region's corners through the page's
/// `f32` `Transform` and the caller then `post_translate`s by the result.
/// Both steps are exact at ordinary magnifications and **both fail in the
/// same way at deep zoom**, because they do their arithmetic at the
/// magnitude of the device coordinate rather than at the magnitude of the
/// answer.
///
/// `f32` carries 24 bits of significand, so above 16.7 M the gap between
/// representable values exceeds 1. At a scale of 2.15 M a point 700 units
/// up the page lands at `y = 1.5e9`, where that gap is **128 pixels** — so
/// a 600-pixel-tall viewport is measured as the difference of two numbers
/// quantised to multiples of 128 and comes out **512**. Measured, on a
/// requested 800×600 viewport:
///
/// | scale | raster returned |
/// |---:|---|
/// | 10 000 | 800×602 |
/// | 100 000 | 800×592 |
/// | 1 000 000 | 800×640 |
/// | 2 152 300 | **800×512** |
///
/// The width holds because that test point is near `x = 100`; the height
/// collapses because it is near `y = 700`. **Deep-zoom fidelity therefore
/// depends on where you are on the page**, which is not a property anyone
/// would guess and is the whole reason this is worth a separate function.
///
/// # What the `f64` buys, and where `f32` is still fine
///
/// The rasteriser is `f32` and stays `f32` — that is `tiny_skia`'s type and
/// changing it is not on the table. What matters is that the numbers handed
/// TO it are small: this function subtracts the region's device origin
/// **before** narrowing, so the translation `tiny_skia` receives is the
/// distance from the region's own corner (a few hundred) rather than from
/// the page's (a few billion). The large magnitudes exist only inside `f64`
/// arithmetic here and never reach the transform.
///
/// # Returns
///
/// `(width, height, base_ctm)`, or `None` if the mapping is not finite or
/// the region is empty in device space.
#[must_use]
pub fn region_base_geometry(
    page: &Page,
    scale: f32,
    region: pdfcer_model::page_tree::Rect,
) -> Option<RegionGeometry> {
    region_base_geometry_of(
        page.crop_box,
        page.rotate,
        effective_scale(page, scale),
        region,
    )
}

/// `scale` times the page's `/UserUnit` (ISO 32000-1 §14.11.2 Table 30):
/// device pixels per **default user space unit**, which is what every
/// geometry function here multiplies the page box by.
///
/// `scale` is pixels per 1/72 inch (`dpi / 72`), so a page with
/// `/UserUnit 2` renders at twice the pixels of the same box without it,
/// and a 300-dpi render is 300 dpi of the page's physical size. Exact
/// (returns `scale` unchanged) for the default `user_unit` of `1.0`.
#[must_use]
pub fn effective_scale(page: &Page, scale: f32) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // a pixel scale fits an f32
    let s = (f64::from(scale) * page.user_unit) as f32;
    s
}

/// Everything a caller needs to rasterise one region of a page.
///
/// A struct rather than a tuple because two of the five fields are only
/// meaningful together with a third: `x0`/`y0` are the region's origin in
/// **page-device** space, which is the space a recorded display list's op
/// bounds and clip masks live in, while `ctm` has already had that origin
/// subtracted out. Handing back five positional values invites a caller to
/// apply the offset twice, and that mistake renders a plausible picture of
/// the wrong part of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionGeometry {
    /// Raster width in device pixels.
    pub width: u32,
    /// Raster height in device pixels.
    pub height: u32,
    /// User space → **region-local** device space.
    ///
    /// This said "the translation is the distance from the region's own
    /// corner, so it stays small at any magnification". **It is not
    /// small.** For the usual case of a `CropBox` whose origin is `(0,0)`,
    /// the translation IS `-x0` — the region's device origin — which at a
    /// scale of 8 million is about `-4.4e9`. What stays small is the
    /// RESULT of applying it to a point inside the region, which is a
    /// different quantity and is the one the sentence was reaching for.
    ///
    /// The distinction is not pedantic: a translation of `-4.4e9` in `f32`
    /// is quantised in steps of **512 device pixels**, so a page seeded
    /// from this field alone lands hundreds of pixels from where it
    /// belongs. Use [`Self::ctm64`] for that; this field is for callers
    /// that hand a transform straight to `tiny_skia`.
    pub ctm: Transform,
    /// The same transform in `f64`, un-narrowed.
    ///
    /// The coefficients here are what [`region_base_geometry_of`] computes
    /// before it narrows — so seeding a graphics state from this rather
    /// than from [`Self::ctm`] is the difference between composing a
    /// deep-zoom page against an exact origin and composing it against one
    /// rounded to the nearest 512 pixels.
    pub ctm64: crate::gstate::Mat64,
    /// The region's left edge in page-device space.
    pub x0: f32,
    /// The region's top edge in page-device space.
    pub y0: f32,
}

impl RegionGeometry {
    /// A default-user-space point (§8.3.2.3) to **region-local** device
    /// pixels, through [`Self::ctm64`] in `f64`. This is where the render
    /// returned by [`crate::render_page_region`] paints that point, to within
    /// the deep-zoom bound in [`crate::MAX_GUARANTEED_REGION_SCALE`].
    ///
    /// ```
    /// # use pdfcer_render::region_base_geometry_of;
    /// # use pdfcer_model::page_tree::Rect;
    /// let page = Rect { llx: 0.0, lly: 0.0, urx: 612.0, ury: 792.0 };
    /// let region = Rect { llx: 300.0, lly: 400.0, urx: 300.001, ury: 400.001 };
    /// let g = region_base_geometry_of(page, 0, 1.0e6, region).unwrap();
    /// let (x, y) = g.page_to_device(300.0005, 400.0005);
    /// assert!((x - 500.0).abs() < 1e-3 && (y - 500.0).abs() < 1e-3);
    /// ```
    #[must_use]
    pub fn page_to_device(&self, x: f64, y: f64) -> (f64, f64) {
        self.ctm64.map(x, y)
    }

    /// The inverse of [`Self::page_to_device`]: a region-local device
    /// position (a pointer, a pixel centre) to default user space, in
    /// `f64`. `None` only for a degenerate transform.
    #[must_use]
    pub fn device_to_page(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        self.ctm64.invert().map(|m| m.map(x, y))
    }
}

/// [`region_base_geometry`] against a page box and rotation given
/// directly, for callers that hold those rather than a [`Page`].
///
/// # Why this split exists
///
/// A [`crate::display_list::DisplayList`] outlives the `Page` it was
/// recorded from, and its `replay_region` must compute **exactly** the
/// rectangle a fresh region render would — its own comment says so, and
/// says why: *"a second implementation of the corner mapping is a second
/// place for the `/Rotate` axis swap to be got wrong, and 'byte-identical
/// to a fresh region render' would then be a claim about two different
/// rectangles."*
///
/// That comment was written when both paths called
/// [`region_device_geometry`]. Moving the direct path to `f64` **broke the
/// invariant it asserts**, silently, in the direction the comment predicts
/// — so the fix is this shared entry point rather than a second `f64`
/// implementation on the replay side.
#[must_use]
pub fn region_base_geometry_of(
    crop: pdfcer_model::page_tree::Rect,
    rotate: u16,
    scale: f32,
    region: pdfcer_model::page_tree::Rect,
) -> Option<RegionGeometry> {
    let (sx, ky, kx, sy, tx, ty) = page_coefficients(crop, rotate, scale);
    // Plain multiply-add, NOT `mul_add`. The fused form rounds once where
    // this rounds twice, and `tiny_skia::Transform::map_points` — which the
    // previous implementation used and which poster tiling's whole-page
    // comparison is calibrated against — is unfused. A fused intermediate
    // differs in the last bit, which floors to a different pixel often
    // enough to shift a tile.
    let map = |x: f64, y: f64| (sx * x + kx * y + tx, ky * x + sy * y + ty);
    // THE REGION'S CORNERS STAY `f64`, and this is the opposite of the
    // treatment the PAGE BOX gets in `page_coefficients`. The asymmetry is the
    // measurement:
    //
    // A deep-zoom region is a TINY INTERVAL AROUND A LARGE COORDINATE. At
    // a scale of 4.3 M an 800-pixel viewport is 1.86e-4 pt wide, so its
    // corners are 100.0 ± 9.3e-5 — and `f32` near 100 has a spacing of
    // 7.6e-6, which resolves that half-width to about one part in twelve.
    // Narrowing here was tried and cost the viewport its shape again
    // (a requested 800x600 came back as 790x526 at 4.3 M).
    //
    // The page BOX is different in kind: its corners are the page's own
    // extent, which is what `page_device_geometry` narrows, and matching
    // that bit-for-bit is what keeps a region render byte-identical to a
    // crop of the whole page.
    //
    // ⇒ Narrow what the other path narrows; keep full precision on what
    // only this path sees.
    let corners = [
        map(region.llx, region.lly),
        map(region.urx, region.lly),
        map(region.urx, region.ury),
        map(region.llx, region.ury),
    ];
    let (min_x, min_y, max_x, max_y) = corner_bounds(&corners)?;
    let (x0, y0) = (min_x.floor(), min_y.floor());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let w = (max_x.ceil() - x0).max(0.0) as u32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let h = (max_y.ceil() - y0).max(0.0) as u32;
    if w == 0 || h == 0 {
        return None;
    }
    // The subtraction happens HERE, in `f64`, and only its small result
    // is narrowed. Doing it the other way round -- narrowing `tx` and `x0`
    // and subtracting in `f32` -- is arithmetically identical and
    // numerically useless, because both operands are the large number.
    let ctm64 = crate::gstate::Mat64::from_row(sx, ky, kx, sy, tx - x0, ty - y0);
    // Narrowed here, and ALSO kept whole. The `f32` copy is what
    // `tiny_skia` consumes at the leaves; the `f64` copy is what a
    // content stream's own `cm` operators compose against, and composing
    // against the narrowed one throws away the precision this function
    // spent its whole body protecting, one call later.
    let ctm = ctm64.to_f32();
    #[allow(clippy::cast_possible_truncation)]
    Some(RegionGeometry {
        width: w,
        height: h,
        ctm,
        ctm64,
        x0: x0 as f32,
        y0: y0 as f32,
    })
}

/// The page-to-device coefficients `(sx, ky, kx, sy, tx, ty)` for `crop` at
/// `rotate` and `scale`, in `f64`.
fn page_coefficients(
    crop: pdfcer_model::page_tree::Rect,
    rotate: u16,
    scale: f32,
) -> (f64, f64, f64, f64, f64, f64) {
    // NARROW TO `f32` FIRST, EXACTLY AS `page_device_geometry` DOES, then
    // widen. This looks like a pointless round trip and is the difference
    // between a fix and a regression.
    //
    // The whole-page path truncates the `CropBox` to `f32` before it
    // multiplies. Computing here from the `f64` box instead produces
    // slightly different corner positions, which floor/ceil to a different
    // pixel on some pages — and poster tiling asserts that tiles rendered
    // as regions REASSEMBLE into the whole-page crop. That test went red on
    // the first version of this function, which is exactly what it is for.
    //
    // So the coefficients here are bit-for-bit the page path's. The `f64`
    // is spent on the two places it actually buys something: mapping the
    // corners, and subtracting the region origin from the translation.
    let (llx, lly, urx, ury) = (
        f64::from(crop.llx as f32),
        f64::from(crop.lly as f32),
        f64::from(crop.urx as f32),
        f64::from(crop.ury as f32),
    );
    let s = f64::from(scale.max(0.0));

    // The same four derivations `page_device_geometry` encodes, in `f64`.
    // Kept as explicit coefficient tuples rather than reusing that
    // function's `Transform`, because narrowing to `f32` is exactly the
    // step this function exists to postpone.
    match rotate {
        90 => (0.0, s, s, 0.0, -lly * s, -llx * s),
        180 => (-s, 0.0, 0.0, s, urx * s, -lly * s),
        270 => (0.0, -s, -s, 0.0, ury * s, urx * s),
        _ => (s, 0.0, 0.0, -s, -llx * s, ury * s),
    }
}

/// The device-space bounding box `(min_x, min_y, max_x, max_y)` of
/// `corners`, or `None` when any bound is not finite.
fn corner_bounds(corners: &[(f64, f64); 4]) -> Option<(f64, f64, f64, f64)> {
    let min_x = corners.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let max_x = corners
        .iter()
        .map(|p| p.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = corners.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let max_y = corners
        .iter()
        .map(|p| p.1)
        .fold(f64::NEG_INFINITY, f64::max);
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return None;
    }
    Some((min_x, min_y, max_x, max_y))
}

/// Compute the device pixmap size and base CTM for a page at `scale`
/// (module docs: CropBox → origin, y-flip, clockwise `/Rotate` with
/// axis swap for the odd quarter-turns).
#[must_use]
pub fn page_device_geometry(page: &Page, scale: f32) -> (u32, u32, Transform) {
    let crop = page.crop_box;
    let (llx, lly, urx, ury) = (
        crop.llx as f32,
        crop.lly as f32,
        crop.urx as f32,
        crop.ury as f32,
    );
    let s = effective_scale(page, scale).max(0.0);
    let w = ((urx - llx) * s).ceil().max(0.0) as u32;
    let h = ((ury - lly) * s).ceil().max(0.0) as u32;

    // Derivations (user (x,y) → device (x', y'), y-down):
    //   unrotated: x' = (x−llx)·s          y' = (ury−y)·s
    //   90° CW:    x' = (y−lly)·s          y' = (x−llx)·s
    //   180°:      x' = (urx−x)·s          y' = (y−lly)·s
    //   270° CW:   x' = (ury−y)·s          y' = (urx−x)·s
    // Transform::from_row(sx, ky, kx, sy, tx, ty) encodes
    //   x' = sx·x + kx·y + tx ;  y' = ky·x + sy·y + ty
    // (the §8.3 RAG note's "verify tiny-skia's row order at
    // implementation time" is discharged by the pixel-level tests
    // below).
    match page.rotate {
        90 => (
            h,
            w,
            Transform::from_row(0.0, s, s, 0.0, -lly * s, -llx * s),
        ),
        180 => (
            w,
            h,
            Transform::from_row(-s, 0.0, 0.0, s, urx * s, -lly * s),
        ),
        270 => (
            h,
            w,
            Transform::from_row(0.0, -s, -s, 0.0, ury * s, urx * s),
        ),
        _ => (
            w,
            h,
            Transform::from_row(s, 0.0, 0.0, -s, -llx * s, ury * s),
        ),
    }
}
