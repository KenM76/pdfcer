//! The final ordering of a snap list, and the one rule that bends it: a ce
//! dimension target on the same point as a higher-ranked target ranks with
//! that target, just ahead of it (pdfcer-gui request G339).
//!
//! A ce dimension measuring a drawn hole lies on the drawn outline, so its
//! rim targets coincide with the page path's nodes and on-segment
//! projections. Ranked by kind alone, the drawn target wins and the first
//! pick never anchors. Lifted, the ce dimension target is the default and the
//! drawn one, which commits without an anchor, is still one step behind it.

use std::cmp::Ordering;
use std::collections::HashSet;

use super::geometry::Point;
use super::snap::{self, MAX_CANDIDATES, SnapCandidate};

/// Most (ce dimension target × other target) pairs one query compares. Past
/// it no target is lifted; only adversarial input gets there.
const MAX_LIFT_PAIRS: usize = MAX_CANDIDATES * 16;

/// How far apart a ce dimension target and another target may be and still
/// be one point: the dedup quantum, plus, for a target on a circle of
/// `radius`, the error of a drawn circle's on-segment projection — twice the
/// sagitta of one of [`snap::SNAP_FLATTEN_STEPS`] chords of a quarter-circle
/// Bézier, and the Bézier's own departure from the circle (≤ 2.7e-4 · r).
pub(super) fn coincidence_reach(radius: Option<f64>) -> f64 {
    let half_chord = std::f64::consts::FRAC_PI_4 / snap::SNAP_FLATTEN_STEPS as f64;
    let drawn_error = |r: f64| 2.0 * r * (1.0 - half_chord.cos()) + 3.0e-4 * r;
    let radius = radius.filter(|r| r.is_finite() && *r > 0.0);
    snap::DEDUP_QUANTUM + radius.map_or(0.0, drawn_error)
}

/// Sort by (rank, distance to `query`), lifting each ce dimension target to
/// the best coincident target's rank and distance; cap the list; drop a
/// target coincident with an earlier one of the same provenance (a ce
/// dimension target and a page target on one point both stay, since they
/// commit differently). `reach[i]` is [`coincidence_reach`] for candidate
/// `i`; a missing entry lifts nothing.
pub(super) fn finalize_reaching(
    cands: Vec<SnapCandidate>,
    reach: &[f64],
    query: Point,
) -> Vec<SnapCandidate> {
    let lifts = lifts(&cands, reach, query);
    let mut keyed: Vec<((u8, f64, u8), SnapCandidate)> = cands
        .into_iter()
        .zip(lifts)
        .map(|(c, lift)| {
            let key = lift.map_or((c.kind.priority(), c.point.distance(query), 1), |(r, d)| {
                (r, d, 0)
            });
            (key, c)
        })
        .collect();
    keyed.sort_by(|(ka, a), (kb, b)| {
        ka.0.cmp(&kb.0)
            .then_with(|| ka.1.total_cmp(&kb.1))
            .then_with(|| ka.2.cmp(&kb.2))
            .then_with(|| tie_break(a, b))
    });
    keyed.truncate(MAX_CANDIDATES);
    let mut seen: HashSet<((i64, i64), bool)> = HashSet::new();
    keyed
        .into_iter()
        .map(|(_, c)| c)
        .filter(|c| seen.insert((snap::quantize(c.point), c.ce_dimension.is_some())))
        .collect()
}

/// For each candidate, the (rank, distance) it is lifted to: the best target
/// that is not a ce dimension's, outranks it and lies within its reach.
fn lifts(cands: &[SnapCandidate], reach: &[f64], query: Point) -> Vec<Option<(u8, f64)>> {
    let ce = cands.iter().filter(|c| c.ce_dimension.is_some()).count();
    let pairs = ce.saturating_mul(cands.len().saturating_sub(ce));
    let lift = |(i, c): (usize, &SnapCandidate)| {
        let r = *reach.get(i).filter(|_| c.ce_dimension.is_some())?;
        let own = c.kind.priority();
        cands
            .iter()
            .filter(|o| o.ce_dimension.is_none() && o.kind.priority() < own)
            .filter(|o| o.point.distance(c.point) <= r)
            .map(|o| (o.kind.priority(), o.point.distance(query)))
            .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)))
    };
    if pairs > MAX_LIFT_PAIRS {
        return vec![None; cands.len()];
    }
    cands.iter().enumerate().map(lift).collect()
}

/// Everything after rank and distance, so the order never depends on
/// insertion order.
fn tie_break(a: &SnapCandidate, b: &SnapCandidate) -> Ordering {
    a.point
        .x
        .total_cmp(&b.point.x)
        .then_with(|| a.point.y.total_cmp(&b.point.y))
        .then_with(|| a.source_object.cmp(&b.source_object))
        .then_with(|| a.source_annotation.cmp(&b.source_annotation))
        .then_with(|| a.source.cmp(&b.source))
}
