//! Flat coordinate-array helpers shared by the move and rotate verbs here
//! and by core's resize and widget-angle code.

use pdfcer_geom::geometry::{Matrix, Point};
use pdfcer_model::object::{Dict, Object};

/// Map a flat `[x y x y ...]` coordinate array through an arbitrary matrix
/// (`Pass 155.0`), appending every pair it actually mapped to `before` (as
/// read) and `after` (as written) — `Pass 155.1`.
///
/// The third of the family beside `scale_flat` (pdfcer-core) and
/// `translate_flat`, and the general one -- both of those are special cases
/// of it. They are kept separate rather than collapsed because a
/// translate and a scale have exact
/// closed forms that a general matrix multiply would replace with four
/// multiplies and two adds per point, and because their signatures say what
/// they do at the call site.
///
/// Odd-length and non-numeric elements are copied through unchanged: pdfcer
/// does not repair a producer's geometry as a side effect of rotating it.
///
/// # Why the two output vectors, rather than a `flat_points` sibling
///
/// `Pass 155.1` needs the **bound of the rotated geometry** to derive a
/// `/Rect` from the artwork instead of from the previous `/Rect`, and the
/// bound of the geometry **as it was** to recover the border allowance the
/// old rectangle carried. A rotation is not derivable from an axis-aligned
/// bound, so both point sets are genuinely needed.
///
/// The obvious shape — a `flat_points(items)` helper beside this one,
/// documented as *"uses the same pairing rule"* — is exactly the failure
/// `R243` was minted for: **two call sites that must agree about a rule
/// neither can read back from the file, with the agreement living in a
/// comment.** The pairing rule is not trivial (it steps in twos, copies a
/// non-numeric pair through *unchanged*, and preserves a trailing odd
/// element), so a second implementation would silently disagree the first
/// time a producer wrote a malformed array — and the disagreement would
/// surface as a `/Rect` that does not bound the geometry, which nothing
/// checks. So there is **one** walker, and the points come out of it.
///
/// A pair that is copied through unchanged is deliberately **not**
/// collected: pdfcer did not rotate it, so bounding it as though it had
/// would put the rectangle somewhere the artwork is not.
pub fn map_flat_collecting(
    items: &[Object],
    m: Matrix,
    before: &mut Vec<(f64, f64)>,
    after: &mut Vec<(f64, f64)>,
) -> Vec<Object> {
    let mut out = Vec::with_capacity(items.len());
    let mut i = 0usize;
    while i.saturating_add(1) < items.len() {
        match (
            items.get(i).and_then(Object::as_number),
            items.get(i.saturating_add(1)).and_then(Object::as_number),
        ) {
            (Some(x), Some(y)) => {
                let p = m.map_point(Point { x, y });
                before.push((x, y));
                after.push((p.x, p.y));
                out.push(Object::Real(p.x));
                out.push(Object::Real(p.y));
            }
            _ => {
                out.extend(items.get(i).into_iter().cloned());
                out.extend(items.get(i.saturating_add(1)).into_iter().cloned());
            }
        }
        i = i.saturating_add(2);
    }
    // A trailing odd element, if the producer wrote one.
    if i < items.len() {
        out.extend(items.get(i).into_iter().cloned());
    }
    out
}

/// The smallest upright box `[minx, miny, maxx, maxy]` containing every
/// point in `pts` (`Pass 155.1`).
///
/// `None` for an empty slice or one whose points are not all finite — a
/// hostile or malformed coordinate must not silently produce an infinite
/// `/Rect`, and the callers each have a documented fallback for `None`.
pub fn bound_points(pts: &[(f64, f64)]) -> Option<[f64; 4]> {
    if pts.is_empty() {
        return None;
    }
    let (mut lo_x, mut lo_y) = (f64::INFINITY, f64::INFINITY);
    let (mut hi_x, mut hi_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for &(x, y) in pts {
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        lo_x = lo_x.min(x);
        lo_y = lo_y.min(y);
        hi_x = hi_x.max(x);
        hi_y = hi_y.max(y);
    }
    Some([lo_x, lo_y, hi_x, hi_y])
}

/// The smallest upright box containing `bbox`'s four corners after `m` —
/// ISO 32000-1 §12.5.5 **step (a)**, in `f64` (`Pass 155.1`).
///
/// # Why this is here and not shared with `pdfcer-render`'s copy
///
/// `pdfcer-render::annot` performs the identical computation in `f32`,
/// because its result feeds a `tiny_skia::Transform` in the paint path.
/// Sharing would mean either putting an `f32` helper in `pdfcer-core` (which
/// has no business carrying the renderer's numeric type) or making the paint
/// path convert per annotation. The two are kept separate **deliberately**,
/// and the reason is written here so the next reader does not "fix" it:
/// this is step (a) alone — six lines of min/max over four mapped corners —
/// not §12.5.5's placement algorithm, which lives in `pdfcer-render` in one
/// place and is now public as `appearance_placement`.
///
/// `None` when the transformed box is degenerate on either axis or not
/// finite: the step-(b) fit matrix is then singular and §12.5.5 specifies no
/// handling, so the caller falls back rather than dividing by zero.
pub fn transformed_box_bound(bbox: [f64; 4], m: Matrix) -> Option<[f64; 4]> {
    let [x0, y0, x1, y1] = bbox;
    let (minx, maxx) = (x0.min(x1), x0.max(x1));
    let (miny, maxy) = (y0.min(y1), y0.max(y1));
    let mapped: Vec<(f64, f64)> = [(minx, miny), (maxx, miny), (maxx, maxy), (minx, maxy)]
        .into_iter()
        .map(|(x, y)| {
            let p = m.map_point(Point { x, y });
            (p.x, p.y)
        })
        .collect();
    let bound = bound_points(&mapped)?;
    if (bound[2] - bound[0]) <= MIN_PLACEMENT_EXTENT
        || (bound[3] - bound[1]) <= MIN_PLACEMENT_EXTENT
    {
        return None;
    }
    Some(bound)
}

/// The degeneracy floor below which §12.5.5's step-(b) fit is treated as
/// singular (`Pass 155.1`).
///
/// The same value as `pdfcer-render::annot`'s `MIN_BOX_EXTENT`, and the same
/// justification: the standard specifies no handling for a collapsed
/// appearance box, so pdfcer refuses to derive a placement from one rather
/// than dividing by an extent of zero.
const MIN_PLACEMENT_EXTENT: f64 = 1e-6;

/// Translate a flat `[x y x y …]` coordinate array by `(dx, dy)`.
///
/// Shared by `/L`, `/Vertices`, `/QuadPoints`, `/CL` and each stroke of an
/// `/InkList`, because all five are the same shape and a per-key
/// reimplementation is how one of them ends up translating only its `x`s.
///
/// An **odd-length** array is malformed (§12.5.6.x all specify pairs). The
/// trailing lone value is copied through unchanged rather than dropped or
/// paired with a zero: pdfcer does not repair a producer's geometry as a side
/// effect of moving it, and silently discarding a number would change the
/// array's length under a caller that counts.
///
/// A non-numeric element is copied through for the same reason.
/// Whether a `/Filter` value is exactly `/FlateDecode`, bare or as a
/// one-element array.
/// An annotation's geometry keys (`/L`, `/Vertices`, `/QuadPoints`, `/CL`,
/// `/InkList`) translated by `(dx, dy)`, each resolved through `resolve`;
/// keys absent or empty are omitted. In this fixed order so a disclosure
/// listing them is stable. `/InkList` is an array OF point arrays.
pub fn translated_geometry(
    dict: &Dict,
    resolve: &dyn Fn(&Object) -> Object,
    dx: f64,
    dy: f64,
) -> Vec<(&'static [u8], Object)> {
    let mut out = Vec::new();
    for key in [
        b"L".as_slice(),
        b"Vertices".as_slice(),
        b"QuadPoints".as_slice(),
        b"CL".as_slice(),
    ] {
        if let Some(Object::Array(items)) = dict.get(key).map(resolve)
            && !items.is_empty()
        {
            out.push((key, Object::Array(translate_flat(&items, dx, dy))));
        }
    }
    if let Some(Object::Array(strokes)) = dict.get(b"InkList").map(resolve)
        && !strokes.is_empty()
    {
        let moved = strokes
            .iter()
            .map(|stroke| match resolve(stroke) {
                Object::Array(pts) => Object::Array(translate_flat(&pts, dx, dy)),
                other => other,
            })
            .collect();
        out.push((b"InkList".as_slice(), Object::Array(moved)));
    }
    out
}

fn translate_flat(items: &[Object], dx: f64, dy: f64) -> Vec<Object> {
    items
        .iter()
        .enumerate()
        .map(|(i, o)| match o.as_number() {
            Some(v) => Object::Real(v + if i % 2 == 0 { dx } else { dy }),
            None => o.clone(),
        })
        .collect()
}
