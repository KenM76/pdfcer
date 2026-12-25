//! Measurement scales (`/Measure`, ISO 32000-2 §12.9) that a page scale
//! shares with pages it does not scale: what the scaled pages do about it,
//! and which existing scales a scaled page could point at instead.
//!
//! A scale belongs to pdf dimensions (CAD-exported) or ce dimensions
//! (pdfcer-authored); either way a page scale must not change what an
//! unscaled page measures.

use std::collections::HashSet;

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_session::session::SessionCore;

use crate::scale::fits_pdf_real;

/// Relative difference under which two conversion factors are the same
/// scale: a PDF real is read back with about seven significant digits.
pub const FACTOR_TOLERANCE: f64 = 1e-5;

/// Smallest non-zero magnitude of a PDF real (ISO 32000-2 Annex C).
const PDF_REAL_MIN: f64 = 1.175e-38;

/// Deepest reference chain followed when copying a scale.
const COPY_DEPTH: usize = 16;

/// What a page scale does with a `/Measure` that a scaled page shares with a
/// page outside the selection. A scale only scaled pages use is rescaled in
/// place whichever is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum SharedMeasure {
    /// Copy the scale for the scaled pages and rescale the copy; the shared
    /// original is untouched.
    #[default]
    NewCopy,
    /// Point the scaled pages at this existing scale, whose conversion
    /// factor must already equal the one the scaled page needs.
    Reuse(ObjId),
}

/// An existing `/Measure` whose rectilinear conversion factor equals a
/// requested one.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct MatchingMeasure {
    /// The measure object; pass it to [`SharedMeasure::Reuse`].
    pub id: ObjId,
    /// Its conversion factor (`/X`, first number format, `/C`).
    pub factor: f64,
    /// Its unit label (`/X`, first number format, `/U`), when readable.
    pub unit: Option<String>,
    /// The 0-based pages whose viewports or annotations use it, ascending.
    pub pages: Vec<usize>,
}

/// A `/Measure` that pages being scaled share with pages that are not, as
/// [`PageOps::shared_measures`](crate::verbs::page_handle::PageOps::shared_measures)
/// reports it. One finding per measure and per factor the scaled pages need.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SharedMeasureFinding {
    /// The shared measure object.
    pub id: ObjId,
    /// Its unit label (`/X`, first number format, `/U`), when readable.
    pub unit: Option<String>,
    /// The conversion factor the scaled pages need: the present `/C`
    /// divided by the page's scale. Pass it to
    /// [`matching_measures`] to find a scale to reuse.
    pub factor: f64,
    /// The 0-based selected pages that use the measure and need `factor`,
    /// ascending.
    pub scaled_pages: Vec<usize>,
    /// The 0-based pages outside the selection that use the measure,
    /// ascending.
    pub outside_pages: Vec<usize>,
}

/// Whether two conversion factors are the same scale within
/// [`FACTOR_TOLERANCE`]. Zero and non-finite factors match nothing.
#[must_use]
pub fn factors_match(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && a != 0.0
        && b != 0.0
        && (a - b).abs() <= FACTOR_TOLERANCE * a.abs().max(b.abs())
}

/// Whether `new` (a rescaled copy of `old`) holds only numbers a PDF real
/// can write: in range, and not rounded to zero.
pub(crate) fn representable(resolve: &dyn Fn(&Object) -> Object, old: &Dict, new: &Dict) -> bool {
    [&b"X"[..], b"Y", b"D", b"A"].into_iter().all(|key| {
        match (
            first_factor(resolve, new, key),
            first_factor(resolve, old, key),
        ) {
            (Some(n), Some(o)) => {
                fits_pdf_real(n)
                    && (n == 0.0) == (o == 0.0)
                    && (n == 0.0 || n.abs() >= PDF_REAL_MIN)
            }
            _ => true,
        }
    })
}

/// The `/C` of the first number format in `measure[key]`.
fn first_factor(resolve: &dyn Fn(&Object) -> Object, measure: &Dict, key: &[u8]) -> Option<f64> {
    let array = resolve(measure.get(key)?);
    let first = resolve(array.as_array()?.first()?);
    resolve(first.as_dict()?.get(b"C")?).as_number()
}

/// A rectilinear measure's conversion factor and unit label. `None` for a
/// geospatial measure or one with no readable `/X` factor.
pub(crate) fn rectilinear(
    resolve: &dyn Fn(&Object) -> Object,
    measure: &Dict,
) -> Option<(f64, Option<String>)> {
    let rectilinear = measure
        .get(b"Subtype")
        .map(resolve)
        .is_none_or(|s| s.as_name().is_some_and(|n| n.as_bytes() == b"RL"));
    if !rectilinear {
        return None;
    }
    let factor = first_factor(resolve, measure, b"X")?;
    let array = resolve(measure.get(b"X")?);
    let first = resolve(array.as_array()?.first()?);
    let unit = first
        .as_dict()
        .and_then(|d| d.get(b"U"))
        .map(resolve)
        .and_then(|u| match u {
            Object::String(b) => Some(String::from_utf8_lossy(&b).into_owned()),
            _ => None,
        });
    Some((factor, unit))
}

fn resolve_in(core: &SessionCore, o: &Object) -> Object {
    match o {
        Object::Reference(r) => core.value(*r).cloned().unwrap_or(Object::Null),
        other => other.clone(),
    }
}

/// Each indirect `/Measure` a page's viewports or annotations point at.
pub(crate) fn page_measures(core: &SessionCore, page: &Page) -> Vec<ObjId> {
    let resolve = |o: &Object| resolve_in(core, o);
    let Some(Object::Dict(dict)) = core.value(page.id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in [&b"VP"[..], b"Annots"] {
        let Some(array) = dict.get(key).map(resolve) else {
            continue;
        };
        for item in array.as_array().into_iter().flatten() {
            let held = resolve(item);
            if let Some(Object::Reference(m)) = held.as_dict().and_then(|d| d.get(b"Measure")) {
                out.push(*m);
            }
        }
    }
    out
}

/// The measures used by a page outside `targets`.
pub(crate) fn outside_users(
    core: &SessionCore,
    pages: &[Page],
    targets: &[usize],
) -> HashSet<ObjId> {
    pages
        .iter()
        .enumerate()
        .filter(|(i, _)| !targets.contains(i))
        .flat_map(|(_, page)| page_measures(core, page))
        .collect()
}

/// `o` with every reference replaced by the value it names, so the result
/// carries no object numbers.
pub(crate) fn flatten(core: &SessionCore, o: &Object, depth: usize) -> Object {
    if depth > COPY_DEPTH {
        return Object::Null;
    }
    match o {
        Object::Reference(r) => core
            .value(*r)
            .map_or(Object::Null, |v| flatten(core, v, depth + 1)),
        Object::Array(items) => {
            Object::Array(items.iter().map(|i| flatten(core, i, depth + 1)).collect())
        }
        Object::Dict(d) => {
            let mut out = Dict::new();
            for (k, v) in d.iter() {
                out.insert(Name::from(k.as_bytes()), flatten(core, v, depth + 1));
            }
            Object::Dict(out)
        }
        other => other.clone(),
    }
}

/// Every indirect measure in the document whose rectilinear conversion
/// factor equals `factor` within [`FACTOR_TOLERANCE`], ascending by object
/// number. Read-only. Only measures held as their own object are listed: a
/// scale written directly inside a viewport cannot be shared.
///
/// # Errors
///
/// [`page_tree::PageTreeError`] when the page tree cannot be walked.
pub fn matching_measures(
    core: &SessionCore,
    factor: f64,
) -> Result<Vec<MatchingMeasure>, page_tree::PageTreeError> {
    let resolve = |o: &Object| resolve_in(core, o);
    let mut found: Vec<MatchingMeasure> = Vec::new();
    for (index, page) in page_tree::pages_in(core)?.iter().enumerate() {
        for id in page_measures(core, page) {
            if let Some(known) = found.iter_mut().find(|m| m.id == id) {
                if known.pages.last() != Some(&index) {
                    known.pages.push(index);
                }
                continue;
            }
            let Some(Object::Dict(m)) = core.value(id) else {
                continue;
            };
            let Some((c, unit)) = rectilinear(&resolve, m) else {
                continue;
            };
            if factors_match(c, factor) {
                found.push(MatchingMeasure {
                    id,
                    factor: c,
                    unit,
                    pages: vec![index],
                });
            }
        }
    }
    found.sort_by_key(|m| m.id.num);
    Ok(found)
}
