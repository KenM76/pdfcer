//! Where an annotation's appearance stream is placed: ISO 32000-1 §12.5.5's
//! `/BBox` fit and §12.5.3's `NoRotate` / `NoZoom` fixing.

use pdfcer_annot::annot::Annotation;
use pdfcer_model::page_tree::Rect;
use tiny_skia::{Point, Transform};

use super::MIN_BOX_EXTENT;
use crate::gstate::{GraphicsState, Mat64};

/// An appearance's `/BBox` after its `/Matrix` (§12.5.5 step a), as
/// `[minx, miny, maxx, maxy]`.
#[derive(Debug, Clone, Copy)]
pub(super) struct AppearanceBox {
    /// What ordinary placement fits to `/Rect`.
    narrow: [f32; 4],
    /// The same box without the `f32` rounding of its corners, for deep
    /// zoom: a corner near 2,384 pt rounds by up to 0.00012 pt, which
    /// stretches the fit by two pixels at 20,000 px per point.
    precise: [f64; 4],
}

/// The initial graphics state an appearance stream runs under: §12.5.5's
/// `A` (the `/BBox` fit) applied to the page CTM, with the `NoRotate` /
/// `NoZoom` fixing of [`fixed_placement_ctm`]. At deep zoom
/// ([`Mat64::needs_precise_paths`]) it is composed in `f64`, so the
/// appearance lands where its `/Rect` maps.
pub(super) fn placed_state(
    base: Mat64,
    tbox: AppearanceBox,
    rect: Rect,
    annot: &Annotation,
    magnification: Option<f32>,
) -> GraphicsState {
    let fixed = fixed_placement_ctm(base, annot, rect, magnification);
    if !base.needs_precise_paths() {
        return GraphicsState::default_with_ctm(fit_matrix(tbox, rect).post_concat(fixed));
    }
    let fixed64 = if fixed == base.to_f32() {
        base
    } else {
        // The linear part is a scale, exact in `f32`; the translation keeps
        // `anchor = base(llx, ury)` fixed, recomputed here in `f64`.
        let (ax, ay) = base.map(rect.llx, rect.ury);
        let lin = Mat64::from_f32(Transform {
            tx: 0.0,
            ty: 0.0,
            ..fixed
        });
        let (lx, ly) = lin.map(rect.llx, rect.ury);
        Mat64::from_row(lin.sx, lin.ky, lin.kx, lin.sy, ax - lx, ay - ly)
    };
    let [tminx, tminy, tmaxx, tmaxy] = tbox.precise;
    let (sx, sy) = (
        rect.width() / (tmaxx - tminx),
        rect.height() / (tmaxy - tminy),
    );
    let fit = Mat64::from_row(
        sx,
        0.0,
        0.0,
        sy,
        rect.llx - sx * tminx,
        rect.lly - sy * tminy,
    );
    GraphicsState::default_with_ctm64(fit.post_concat(fixed64))
}

/// The page-to-device transform an annotation's appearance is placed under,
/// after §12.5.3's `NoZoom` and `NoRotate` adjustment.
///
/// Both flags keep the upper-left corner of `/Rect` where the page transform
/// puts it — the one position §12.5.3 fixes — and change only how the
/// appearance turns and scales about that point:
///
/// * `NoRotate` drops the transform's rotation, keeping its scale and its
///   y-flip, so the appearance stays upright on the output whatever the
///   page's `/Rotate`.
/// * `NoZoom` divides out `magnification` ([`RenderOptions::view_magnification`]).
///   `None` is 100 %, the print answer, and leaves the scale alone.
///
/// A `/Text` annotation behaves as if both flags were set (§12.5.6.4). With
/// neither, `base_ctm` comes back unchanged.
///
/// [`RenderOptions::view_magnification`]: crate::RenderOptions::view_magnification
fn fixed_placement_ctm(
    base_ctm: Mat64,
    annot: &Annotation,
    rect: Rect,
    magnification: Option<f32>,
) -> Transform {
    let base_ctm = base_ctm.to_f32();
    let text = annot.subtype == b"Text";
    let no_rotate = text || annot.flags.no_rotate();
    let zoom = magnification
        .filter(|m| m.is_finite() && *m > 0.0)
        .filter(|_| text || annot.flags.no_zoom());
    if !no_rotate && zoom.is_none() {
        return base_ctm;
    }
    let det = base_ctm.sx * base_ctm.sy - base_ctm.kx * base_ctm.ky;
    let scale = det.abs().sqrt();
    if !scale.is_finite() || scale <= 0.0 {
        return base_ctm;
    }
    let k = zoom.map_or(1.0, |m| 1.0 / m);
    let linear = if no_rotate {
        Transform::from_row(scale * k, 0.0, 0.0, scale * k * det.signum(), 0.0, 0.0)
    } else {
        Transform::from_row(
            base_ctm.sx * k,
            base_ctm.ky * k,
            base_ctm.kx * k,
            base_ctm.sy * k,
            0.0,
            0.0,
        )
    };
    #[allow(clippy::cast_possible_truncation)]
    let (px, py) = (rect.llx as f32, rect.ury as f32);
    let mut anchor = Point::from_xy(px, py);
    base_ctm.map_point(&mut anchor);
    Transform::from_translate(-px, -py)
        .post_concat(linear)
        .post_concat(Transform::from_translate(anchor.x, anchor.y))
}

/// §12.5.5 step b: the scale-and-translate matrix **A** mapping the
/// transformed appearance box `tbox` (`[minx, miny, maxx, maxy]`) onto the
/// annotation `/Rect`, **independently in x and y** (anisotropic — aspect
/// ratio is not preserved; normative).
///
/// A maps `tbox` lower-left → `/Rect` lower-left and `tbox` upper-right →
/// `/Rect` upper-right, so
/// `sx = Rect.width / tbox.width`, `sy = Rect.height / tbox.height`,
/// `tx = Rect.llx − sx·tbox.minx`, `ty = Rect.lly − sy·tbox.miny`.
/// `tbox`'s extents are guaranteed positive by
/// [`transformed_appearance_box`], so the divisions are safe here.
pub(super) fn fit_matrix(tbox: AppearanceBox, rect: Rect) -> Transform {
    let [tminx, tminy, tmaxx, tmaxy] = tbox.narrow;
    let sx = (rect.width() as f32) / (tmaxx - tminx);
    let sy = (rect.height() as f32) / (tmaxy - tminy);
    let tx = rect.llx as f32 - sx * tminx;
    let ty = rect.lly as f32 - sy * tminy;
    Transform::from_row(sx, 0.0, 0.0, sy, tx, ty)
}

/// §12.5.5 step a: transform the corners of `bbox` (normalised
/// `[minx, miny, maxx, maxy]`) by `matrix` and return the smallest upright
/// rectangle enclosing the resulting quadrilateral as
/// `[minx, miny, maxx, maxy]`.
///
/// Returns `None` when that box is degenerate (either extent
/// ≤ [`MIN_BOX_EXTENT`]) — the step-b fit matrix is then singular
/// (division by zero on the collapsed axis), and §12.5.5 specifies no
/// handling, so the caller paints nothing and names it rather than
/// fabricating a placement (risk X2 / §12.5.5 RAG negative result).
pub(super) fn transformed_appearance_box(
    bbox: [f64; 4],
    matrix: Transform,
) -> Option<AppearanceBox> {
    let [minx, miny, maxx, maxy] = bbox;
    let mut corners = [
        Point::from_xy(minx as f32, miny as f32),
        Point::from_xy(maxx as f32, miny as f32),
        Point::from_xy(maxx as f32, maxy as f32),
        Point::from_xy(minx as f32, maxy as f32),
    ];
    matrix.map_points(&mut corners);

    let (mut tminx, mut tminy) = (f32::INFINITY, f32::INFINITY);
    let (mut tmaxx, mut tmaxy) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for p in corners {
        tminx = tminx.min(p.x);
        tminy = tminy.min(p.y);
        tmaxx = tmaxx.max(p.x);
        tmaxy = tmaxy.max(p.y);
    }
    // NaN/inf guard (a hostile /Matrix could produce them) and degeneracy.
    if !(tminx.is_finite() && tminy.is_finite() && tmaxx.is_finite() && tmaxy.is_finite()) {
        return None;
    }
    if (tmaxx - tminx) <= MIN_BOX_EXTENT || (tmaxy - tminy) <= MIN_BOX_EXTENT {
        return None;
    }
    Some(AppearanceBox {
        narrow: [tminx, tminy, tmaxx, tmaxy],
        precise: precise_box(bbox, matrix),
    })
}

/// The box of [`transformed_appearance_box`] from the corners as written.
fn precise_box([minx, miny, maxx, maxy]: [f64; 4], matrix: Transform) -> [f64; 4] {
    let m = Mat64::from_f32(matrix);
    let corners =
        [(minx, miny), (maxx, miny), (maxx, maxy), (minx, maxy)].map(|(x, y)| m.map(x, y));
    let fold = |pick: fn(&(f64, f64)) -> f64, join: fn(f64, f64) -> f64, start: f64| {
        corners.iter().map(pick).fold(start, join)
    };
    [
        fold(|p| p.0, f64::min, f64::INFINITY),
        fold(|p| p.1, f64::min, f64::INFINITY),
        fold(|p| p.0, f64::max, f64::NEG_INFINITY),
        fold(|p| p.1, f64::max, f64::NEG_INFINITY),
    ]
}
