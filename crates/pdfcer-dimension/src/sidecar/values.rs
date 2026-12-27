//! Small typed readers and writers for the sidecar's scalar, point and name values.

use super::*;

/// A strictly-positive, finite, sanely-bounded number from the file, or `None`.
///
/// The bound is [`MAX_PAGE_VALUE`] for the same reason the geometry guard uses
/// it: a text height of 1e9 points is not a preference, and letting it reach
/// the writer produces a `/Rect` that breaks every reader downstream.
pub(crate) fn positive_of(obj: Option<&Object>) -> Option<f64> {
    let v = obj.and_then(Object::as_number)?;
    (v.is_finite() && v > 0.0 && v <= MAX_PAGE_VALUE).then_some(v)
}

/// A `[g]`, `[r g b]` or `[c m y k]` colour array (the length names the
/// device space, as for `/C`) with every component in 0.0-1.0, or `None`.
///
/// Out-of-range components inherit rather than clamp - same argument as
/// [`read_style_keys`]: a clamped colour is a colour the operator never chose.
pub(super) fn color_of(obj: Option<&Object>) -> Option<Color> {
    let a = obj.and_then(Object::as_array)?;
    let mut c = Vec::with_capacity(a.len());
    for o in a {
        let v = o.as_number()?;
        if !(v.is_finite() && (0.0..=1.0).contains(&v)) {
            return None;
        }
        c.push(v);
    }
    match *c.as_slice() {
        [v] => Some(Color::Gray(v)),
        [r, g, b] => Some(Color::Rgb(r, g, b)),
        [cy, m, y, k] => Some(Color::Cmyk(cy, m, y, k)),
        _ => None,
    }
}

// ---- small object helpers ---------------------------------------------------

/// A point as a two-number array.
pub(super) fn point_array(p: Point) -> Object {
    Object::Array(vec![Object::Real(p.x), Object::Real(p.y)])
}

/// The largest page-space magnitude a sidecar value may claim (Pass 27.3).
///
/// PDF's own architectural limit for a page dimension is 14,400 units (200
/// inches, Annex C.1), so a coordinate or standoff three orders past that is
/// not geometry — it is corruption, a hand edit, or another product's bug.
/// The ceiling is deliberately generous rather than tight: the job here is to
/// stop absurdity reaching the writer, not to second-guess an unusual drawing.
pub const MAX_PAGE_VALUE: f64 = 1.0e7;

/// Whether a page-space number is usable.
///
/// **Public since `Pass 107.0`** and no longer only about file-supplied
/// values: `pdfcer_core::edit::EditSession`'s vertex verbs hold caller-supplied
/// coordinates to the identical test before they reach the writer. One
/// function rather than one rule written twice — two definitions of "a usable
/// page coordinate" would drift, and the drift would show up as a NaN that the
/// reader rejects but the writer accepted (R92).
///
/// # Why this guard exists
///
/// These values come out of the FILE, and everything downstream of them is
/// geometry that ends up in `/Rect` and `/L`. Measured on 2026-08-05, with no
/// guard:
///
/// - `/Offset 1e308` wrote a **300-digit decimal** into `/Rect`, far past
///   PDF's ~3.4e38 architectural limit for a real;
/// - `/Offset inf` made the dimension **silently vanish** — `/Rect [-2 -2 3
///   3]`, `/L [0 0 0 0]` — while `/Contents` still read "200.00 pt". A
///   measurement that disappears while still claiming a value is the worst of
///   the available outcomes, because nothing on screen says anything is wrong.
///
/// The bounds accumulator already drops non-finite points, which is what makes
/// the failure quiet rather than loud. This stops it upstream instead.
#[must_use]
pub fn usable_page_value(v: f64) -> bool {
    v.is_finite() && v.abs() <= MAX_PAGE_VALUE
}

/// A file-supplied placement scalar, or the 0.0 default if it is unusable.
///
/// Defaulting rather than dropping the record: a standoff is a presentation
/// detail with a meaningful zero, so a corrupt one costs the operator the
/// dimension's POSITION, not the dimension. The measured points are held to a
/// stricter standard below, because a dimension whose geometry is corrupt has
/// no meaning to preserve.
/// A per-end extension gap: a usable, non-negative number, else `None` (the
/// standard's gap). A hand-edited negative is dropped rather than drawn.
pub(super) fn gap_of(obj: Option<&Object>) -> Option<f64> {
    obj.and_then(Object::as_number)
        .filter(|v| usable_page_value(*v) && *v >= 0.0)
}

/// A placement scalar within the usable page range, defaulting to `0.0`.
pub(super) fn placement_of(obj: Option<&Object>) -> f64 {
    obj.and_then(Object::as_number)
        .filter(|v| usable_page_value(*v))
        .unwrap_or(0.0)
}

/// A flat `[x1 y1 x2 y2 ...]` array read back as points (`Pass 107.0`).
///
/// `None` — which drops the whole ce-dimension record — for anything that is
/// not an even-length array of at least two coordinates, or that carries a
/// non-finite or out-of-page value. A perimeter reconstructed from half a
/// vertex list would draw a shape the operator never picked AND print a length
/// nobody measured, which is worse than the record being reported missing:
/// the first is a wrong measurement that looks right.
pub(super) fn flat_points(obj: &Object) -> Option<Vec<Point>> {
    let arr = obj.as_array()?;
    if arr.len() < 2 || arr.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(arr.len() / 2);
    // A pairwise walk over the iterator rather than `chunks_exact(2)` plus
    // indexing: the even-length check above already guarantees the pairs, and
    // this form has no index to be out of bounds (`clippy::indexing_slicing`,
    // ARCHITECTURE.md §10).
    let mut it = arr.iter();
    while let (Some(xo), Some(yo)) = (it.next(), it.next()) {
        let x = xo.as_number()?;
        let y = yo.as_number()?;
        if !usable_page_value(x) || !usable_page_value(y) {
            return None;
        }
        out.push(Point::new(x, y));
    }
    Some(out)
}

/// A point read from a two-number array; `None` when a coordinate is missing or unusable.
pub(super) fn point_of(obj: &Object) -> Option<Point> {
    let a = obj.as_array()?;
    let x = a.first()?.as_number()?;
    let y = a.get(1)?.as_number()?;
    // `None` drops the whole dimension record — the sidecar's existing
    // malformed-entry posture. A measured point that is infinite or absurd
    // does not describe anything, and keeping the record would mean drawing a
    // dimension between coordinates nobody chose.
    (usable_page_value(x) && usable_page_value(y)).then(|| Point::new(x, y))
}

/// The sidecar token naming an axis constraint.
pub(super) const fn constraint_token(c: AxisConstraint) -> &'static [u8] {
    match c {
        AxisConstraint::Aligned => b"aligned",
        AxisConstraint::Horizontal => b"horizontal",
        AxisConstraint::Vertical => b"vertical",
    }
}

/// The axis constraint a sidecar token names.
pub(super) fn parse_constraint(bytes: &[u8]) -> Option<AxisConstraint> {
    match bytes {
        b"aligned" => Some(AxisConstraint::Aligned),
        b"horizontal" => Some(AxisConstraint::Horizontal),
        b"vertical" => Some(AxisConstraint::Vertical),
        _ => None,
    }
}

/// A PDF text string (ISO 32000-2 §7.9.2.2): UTF-16BE or UTF-8 behind a
/// byte-order mark, else PDFDocEncoding. Another writer shares this layout
/// (`/PieceInfo /PCft_Measure`), so a group name is a text string, not UTF-8.
pub(super) fn string_of(obj: &Object) -> Option<String> {
    match obj {
        Object::String(bytes) => Some(decode_text_string(bytes).text),
        _ => None,
    }
}

/// The bytes of a name value.
pub(super) fn name_of(obj: Option<&Object>) -> Option<Vec<u8>> {
    obj?.as_name().map(|n| n.as_bytes().to_vec())
}

/// A boolean value, or `None` when absent or not a boolean.
pub(super) fn bool_of(obj: Option<&Object>) -> Option<bool> {
    match obj? {
        Object::Boolean(b) => Some(*b),
        _ => None,
    }
}
