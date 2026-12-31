//! Typed readers for shading-dictionary entries, each resolving a reference first.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;

/// A numeric object as `f64`, resolving a reference first.
pub(super) fn num(doc: &DocumentView<'_>, obj: &Object) -> Option<f64> {
    doc.resolve(obj).as_number()
}

/// A fixed-length numeric array entry, or `None` if absent, not an array,
/// the wrong length, or carrying a non-numeric element.
///
/// Strict about length on purpose: `/Coords` with three numbers is not an
/// axial shading missing one value, it is a file whose geometry pdfcer
/// cannot know, and guessing the fourth would paint a plausible wrong
/// gradient.
pub(super) fn array_n<const N: usize>(
    doc: &DocumentView<'_>,
    dict: &Dict,
    key: &[u8],
) -> Option<[f32; N]> {
    let items = doc.resolve(dict.get(key)?).as_array()?;
    if items.len() != N {
        return None;
    }
    let mut out = [0.0f32; N];
    for (slot, item) in out.iter_mut().zip(items) {
        #[allow(clippy::cast_possible_truncation)]
        {
            *slot = num(doc, item)? as f32;
        }
    }
    Some(out)
}

/// A variable-length numeric array entry (`/Background`, whose length is
/// the colour space's component count rather than a fixed number).
pub(super) fn components(doc: &DocumentView<'_>, dict: &Dict, key: &[u8]) -> Option<Vec<f32>> {
    let items = doc.resolve(dict.get(key)?).as_array()?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        #[allow(clippy::cast_possible_truncation)]
        out.push(num(doc, item)? as f32);
    }
    Some(out)
}

/// A boolean dictionary entry, defaulting to `false` when absent or of the
/// wrong type.
///
/// `Object` has no `as_bool` accessor — booleans are read by matching the
/// variant, which is the idiom the rest of this crate uses.
/// Read a non-negative integer entry, or `None` if it is absent, not a
/// number, or negative.
///
/// Separate from [`num`] because every consumer of one of these
/// (`BitsPerCoordinate`, `BitsPerComponent`, `BitsPerFlag`,
/// `VerticesPerRow`) validates the value against a closed set immediately
/// afterwards, and a negative or fractional value must fail that check
/// rather than wrap into a plausible one.
pub(super) fn uint(doc: &DocumentView<'_>, dict: &Dict, key: &[u8]) -> Option<u32> {
    let v = num(doc, dict.get(key)?)?;
    if !v.is_finite() || v < 0.0 || v > f64::from(u32::MAX) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(v.round() as u32)
}

/// Reads `key` as a boolean; absent or not a boolean reads as `false`.
pub(super) fn boolean(doc: &DocumentView<'_>, dict: &Dict, key: &[u8]) -> bool {
    matches!(
        dict.get(key).map(|o| doc.resolve(o)),
        Some(Object::Boolean(true))
    )
}

/// `/Extend`, default `[false false]` (Tables 80 and 81).
///
/// **Axial and radial `/Extend` do NOT mean the same thing**, which is why
/// this returns the raw flags and decides nothing. Axial extension
/// continues a flat half-plane of the boundary colour indefinitely; radial
/// extension continues the *linear interpolation of centre and radius*, so
/// the circles keep moving and growing. Implementing radial extend as
/// "clamp the parameter to [0,1]" gives the right colour and the wrong
/// shape (`iso32000__s__8.7.4.5__analytic.md`, SH37).
pub(super) fn extend_pair(doc: &DocumentView<'_>, dict: &Dict) -> [bool; 2] {
    let Some(items) = dict
        .get(b"Extend")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_array)
    else {
        return [false, false];
    };
    let get = |i: usize| {
        matches!(
            items.get(i).map(|o| doc.resolve(o)),
            Some(Object::Boolean(true))
        )
    };
    [get(0), get(1)]
}
