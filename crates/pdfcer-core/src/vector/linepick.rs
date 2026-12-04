//! Picking a straight LINE off the page, and deciding what two of them mean.
//!
//! # Why this module exists
//!
//! Every ce-dimension pick model in pdfcer up to now has been *point*-based:
//! [`crate::vector::snap`] answers "what point is near the cursor" and the
//! linear measure tool asks that question three times. That is the right
//! model for dimensioning between two arbitrary locations, and the wrong one
//! for the workflow a CAD operator expects, which is:
//!
//! > select two lines — if they are parallel, dimension the distance between
//! > them; if they meet at an angle, dimension the angle.
//!
//! To do that at all, something has to be able to answer "which LINE did the
//! operator click", as a pair of endpoints, rather than "which point". Before
//! this module nothing could: `snap_candidates` returns single points,
//! [`crate::vector::hit::hit_test_subpaths`] returns subpath *indices*, and
//! [`crate::vector::centerline`] returns two endpoints but only for a filled
//! thin quad (a line drawn as a bar), never an ordinary stroked line.
//!
//! # The pick point is part of the answer, not just a way of finding it
//!
//! `PickedLine` records **where on the line the operator clicked**, and that
//! is load-bearing rather than diagnostic. SolidWorks' own API documentation
//! states it plainly for `AddDimension2`: *"creating an angular dimension
//! between two lines gets different results based on which line endpoints are
//! selected"*, and warns that selecting an entity by name instead of by
//! coordinate *"causes unpredictable results … because you cannot be sure
//! which line endpoint is selected."*
//!
//! Two crossing lines bound **four** angles. Which one the operator wants is
//! decided by which side of each line they clicked on — so a pick model that
//! stored only "line A, line B" would be unable to reproduce the behaviour
//! being copied, and would have to guess. Sourced to
//! `D:\Dev\Rag-Specialized\SolidWorks_Dimensions\solidworks__dimension_and_tolerance_options.md`
//! §G.
//!
//! # What is deliberately NOT decided here
//!
//! How near parallel is parallel. See `ParallelPolicy`.

use super::decompose::{PageObjects, PathObject, Segment, VectorObject};
use super::geometry::Point;
use super::hit::{HitTarget, hit_test_subpaths_of};

use pdfcer_vector::lines::distance_to_segment;
pub use pdfcer_vector::lines::{
    ParallelPolicy, PickedLine, TwoLineRelation, classify_two_lines, measured_angle_degrees,
};

/// Pick the straight line nearest `point`.
///
/// Returns `None` when nothing straight is within `tolerance` — including the
/// case where the nearest thing is a curve. A Bézier is deliberately NOT
/// approximated by its chord: dimensioning "the line" of a curve would
/// measure something the drawing does not contain, and silently treating a
/// curve as a line is the kind of inference project rule 4 exists to stop.
///
/// # Which segment wins
///
/// The nearest one by perpendicular distance to the click. Subpath candidates
/// come from `hit_test_subpaths`, which is already nearest-first, and every
/// straight segment inside each candidate subpath is then measured
/// individually — a subpath is often a polyline, and "the line I clicked" is
/// one of its segments, not all of them.
#[must_use]
pub fn pick_line(
    model: &PageObjects,
    object_index: usize,
    point: Point,
    tolerance: f64,
) -> Option<PickedLine> {
    let Some(VectorObject::Path(path)) = model.objects.get(object_index) else {
        return None;
    };
    pick_line_of(path, HitTarget::Object(object_index), point, tolerance)
}

/// [`pick_line`] against a path this caller already has in hand, told which
/// list it came from.
///
/// # Why the caller supplies `target` rather than this deriving it
///
/// Because it cannot be derived. A [`PathObject`] carries no record of which
/// list holds it — a page object and a form leaf are the *same type*, and
/// that is deliberate: it is what lets one geometry implementation serve
/// both. The provenance is the caller's knowledge, so the caller states it,
/// and a caller that passes the wrong one is making a claim it can be held
/// to rather than tripping over an inference.
///
/// This is the same split [`hit_test_subpaths_of`] makes, for the same
/// reason: the geometry never needed the index; only the lookup did.
#[must_use]
pub fn pick_line_of(
    path: &PathObject,
    target: HitTarget,
    point: Point,
    tolerance: f64,
) -> Option<PickedLine> {
    let subpaths = path.page_subpaths();
    let mut best: Option<(f64, PickedLine)> = None;

    for sp_index in hit_test_subpaths_of(path, point, tolerance) {
        let Some(sp) = subpaths.get(sp_index) else {
            continue;
        };
        let mut from = sp.start;
        for (seg_index, seg) in sp.segments.iter().enumerate() {
            let to = seg.end();
            // Only straight segments. A Cubic is skipped, not chorded.
            if matches!(seg, Segment::Line { .. }) {
                let (dist, proj) = distance_to_segment(point, from, to);
                if dist <= tolerance && best.as_ref().is_none_or(|(d, _)| dist < *d) {
                    best = Some((
                        dist,
                        PickedLine {
                            target,
                            subpath: sp_index,
                            segment: seg_index,
                            start: from,
                            end: to,
                            pick: proj,
                        },
                    ));
                }
            }
            from = to;
        }
        // A closed subpath has an implicit closing segment back to the start
        // which carries no `Segment` of its own. It is a real edge on the
        // page and an operator can click it, so it is pickable — indexed one
        // past the last explicit segment, which is how the rest of this crate
        // already addresses it.
        if sp.closed && from != sp.start {
            let (dist, proj) = distance_to_segment(point, from, sp.start);
            if dist <= tolerance && best.as_ref().is_none_or(|(d, _)| dist < *d) {
                best = Some((
                    dist,
                    PickedLine {
                        target,
                        subpath: sp_index,
                        segment: sp.segments.len(),
                        start: from,
                        end: sp.start,
                        pick: proj,
                    },
                ));
            }
        }
    }
    best.map(|(_, line)| line)
}

/// Pick the straight line nearest `point` **anywhere on the page**.
///
/// [`pick_line`] answers "which segment of *this object* did the operator
/// click"; a canvas click does not come with an object index, so this is the
/// form a shell actually needs. Every object is offered to [`pick_line`] and
/// the nearest straight segment across all of them wins.
///
/// # Why the search is exhaustive rather than short-circuiting
///
/// Returning the first object with a hit would make the answer depend on
/// content-stream order — two edges a fraction of a point apart would resolve
/// to whichever was drawn first, which from the operator's side is
/// indistinguishable from the pick being random. Comparing every candidate
/// costs a pass over the page's objects once per click, which is nothing
/// beside a click, and makes "the nearest line wins" true rather than usually
/// true.
///
/// Ties are broken toward the LOWER object index, so a repeated click on the
/// same spot resolves the same way every time. An arbitrary rule, but a
/// stable one — the alternative is a pick that changes its mind.
///
/// Returns `None` when nothing straight is within `tolerance`, including when
/// the nearest thing is a curve ([`pick_line`] skips those deliberately).
///
/// # FORM CONTENTS ARE SEARCHED, AND THEY DID NOT USED TO BE
///
/// Both [`PageObjects::objects`] and [`PageObjects::leaves`] are offered, so
/// a line drawn inside a form XObject is pickable. The result's
/// [`PickedLine::target`] says which list it came from.
///
/// Before `Pass 138.0` only the page's own list was searched, and a form is
/// not a line, so **a page whose drawing lives inside a form had nothing
/// pickable at all.** The tool was not degraded there; it was inert. That is
/// what most CAD exports look like — measured on the operator's own files:
///
/// | file | page objects | forms | leaves |
/// |---|---:|---:|---:|
/// | a composite conformance page | 28 | 4 | **242** |
/// | a CAD drawing | 129,758 | 1 | **10,256** |
/// | a flat export | 5,903 | 0 | 0 |
///
/// **This was never a regression** — it was true from the day the tool
/// shipped, and it was *invisible* because selection was equally blind, so
/// an operator met the page-sized form long before they met the measure
/// tool. Fixing the click in `Pass 136.0` is what made this the next wall,
/// which is the same "fixing one half exposes the other" shape this
/// subsystem has now produced three times.
///
/// # Authoring against a leaf was allowed before editing one was
///
/// A ce dimension placed against a line inside a form is a **new annotation on
/// the page**, not a change to the form, so nothing here is gated on
/// `FormLeaf::is_editable`. That was written when `is_editable` was a hard
/// `false`; since `Pass 188.0` a leaf that is a path *is* editable, through the
/// form-scoped geometry verbs. **This function is unaffected either way** —
/// the ungating was never a concession to the old answer, it was the
/// observation that authoring and editing are different acts.
///
/// The distinction the target carries is still needed, and for the same
/// reason: a shell has to report which list the line came from and re-resolve
/// it after an edit.
#[must_use]
pub fn pick_line_in_page(model: &PageObjects, point: Point, tolerance: f64) -> Option<PickedLine> {
    let mut best: Option<(f64, PickedLine)> = None;
    let mut consider = |candidate: Option<PickedLine>| {
        let Some(candidate) = candidate else {
            return;
        };
        // Re-measure against the segment actually chosen, so candidates are
        // compared on the same quantity `pick_line_of` used internally.
        let (dist, _) = distance_to_segment(point, candidate.start, candidate.end);
        if best.as_ref().is_none_or(|(d, _)| dist < *d) {
            best = Some((dist, candidate));
        }
    };

    for (index, obj) in model.objects.iter().enumerate() {
        // A form is skipped here for free rather than by a rule: only a
        // `Path` reaches `pick_line_of` at all, and a form is an `Image`. The
        // exclusion `hit_test_point_deep` has to state explicitly is
        // structural in this function, which is why there is no `FormMarquee`
        // analogue to choose from — there is no defensible reading under
        // which a `/BBox` edge is a line the operator drew.
        let VectorObject::Path(path) = obj else {
            continue;
        };
        consider(pick_line_of(
            path,
            HitTarget::Object(index),
            point,
            tolerance,
        ));
    }
    for (index, leaf) in model.leaves.iter().enumerate() {
        let VectorObject::Path(path) = &leaf.object else {
            continue;
        };
        consider(pick_line_of(path, HitTarget::Leaf(index), point, tolerance));
    }

    best.map(|(_, line)| line)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    fn line(sx: f64, sy: f64, ex: f64, ey: f64, px: f64, py: f64) -> PickedLine {
        PickedLine {
            target: HitTarget::Object(0),
            subpath: 0,
            segment: 0,
            start: Point { x: sx, y: sy },
            end: Point { x: ex, y: ey },
            pick: Point { x: px, y: py },
        }
    }

    #[test]
    fn two_parallel_lines_give_their_perpendicular_distance() {
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let b = line(0.0, 25.0, 100.0, 25.0, 50.0, 25.0);
        match classify_two_lines(&a, &b, ParallelPolicy::default()) {
            Some(TwoLineRelation::Parallel { distance }) => {
                assert!((distance - 25.0).abs() < 1e-9, "got {distance}");
            }
            other => panic!("expected Parallel, got {other:?}"),
        }
    }

    /// Parallel does not require the two lines to overlap or be the same
    /// length — offset, staggered edges are the normal CAD case.
    #[test]
    fn parallel_works_for_staggered_lines_of_different_length() {
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let b = line(400.0, 10.0, 430.0, 10.0, 415.0, 10.0);
        match classify_two_lines(&a, &b, ParallelPolicy::default()) {
            Some(TwoLineRelation::Parallel { distance }) => {
                assert!((distance - 10.0).abs() < 1e-9, "got {distance}");
            }
            other => panic!("expected Parallel, got {other:?}"),
        }
    }

    #[test]
    fn collinear_lines_are_reported_as_such_not_as_a_zero_dimension() {
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let b = line(200.0, 0.0, 300.0, 0.0, 250.0, 0.0);
        assert_eq!(
            classify_two_lines(&a, &b, ParallelPolicy::default()),
            Some(TwoLineRelation::Collinear)
        );
    }

    #[test]
    fn perpendicular_lines_give_ninety_degrees() {
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let b = line(0.0, 0.0, 0.0, 100.0, 0.0, 50.0);
        match classify_two_lines(&a, &b, ParallelPolicy::default()) {
            Some(TwoLineRelation::Angled { degrees, .. }) => {
                assert!((degrees - 90.0).abs() < 1e-9, "got {degrees}");
            }
            other => panic!("expected Angled, got {other:?}"),
        }
    }

    /// The behaviour the whole pick model exists for.
    ///
    /// Two lines crossing at the origin bound four angles. Clicking the two
    /// arms that form the 60-degree wedge must give 60; clicking one arm and
    /// the OPPOSITE arm of the other line must give its supplement, 120. An
    /// implementation that recorded only "line A, line B" would return the
    /// same number for both and could not tell these apart.
    #[test]
    fn the_pick_point_selects_which_of_the_four_angles_is_meant() {
        // Line A along +x through the origin, line B at 60 degrees.
        let a_pos = line(-100.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let a_neg = line(-100.0, 0.0, 100.0, 0.0, -50.0, 0.0);
        let (bx, by) = (60f64.to_radians().cos(), 60f64.to_radians().sin());
        let b_pos = line(
            -100.0 * bx,
            -100.0 * by,
            100.0 * bx,
            100.0 * by,
            50.0 * bx,
            50.0 * by,
        );

        let same_side = classify_two_lines(&a_pos, &b_pos, ParallelPolicy::default());
        let opposite = classify_two_lines(&a_neg, &b_pos, ParallelPolicy::default());

        let deg = |r: Option<TwoLineRelation>| match r {
            Some(TwoLineRelation::Angled { degrees, .. }) => degrees,
            other => panic!("expected Angled, got {other:?}"),
        };
        assert!(
            (deg(same_side) - 60.0).abs() < 1e-6,
            "picking both arms of the wedge must give 60, got {}",
            deg(same_side)
        );
        assert!(
            (deg(opposite) - 120.0).abs() < 1e-6,
            "picking the opposite arm must give the supplement 120, got {}",
            deg(opposite)
        );
    }

    /// Two lines that would only meet if extended still define an angle, and
    /// the apex is flagged as virtual so a shell can disclose it.
    #[test]
    fn a_virtual_apex_is_found_and_flagged() {
        let a = line(0.0, 0.0, 50.0, 0.0, 25.0, 0.0);
        let b = line(100.0, 50.0, 150.0, 100.0, 125.0, 75.0);
        match classify_two_lines(&a, &b, ParallelPolicy::default()) {
            Some(TwoLineRelation::Angled {
                apex, apex_is_real, ..
            }) => {
                assert!(!apex_is_real, "the apex is outside both segments");
                assert!(
                    (apex.y).abs() < 1e-9,
                    "the apex must sit on line A's infinite extension, got y={}",
                    apex.y
                );
            }
            other => panic!("expected Angled, got {other:?}"),
        }
    }

    /// The parallel threshold is a POLICY, and changing it changes the answer.
    ///
    /// Pins that the epsilon is actually consulted rather than being a
    /// decorative parameter — the failure mode for a settings-backed value
    /// nobody wired up.
    #[test]
    fn the_parallel_epsilon_is_consulted() {
        // Two lines 0.2 degrees apart.
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let t = 0.2f64.to_radians().tan();
        let b = line(0.0, 20.0, 100.0, 100.0f64.mul_add(t, 20.0), 50.0, 20.0);

        assert!(
            matches!(
                classify_two_lines(&a, &b, ParallelPolicy::from_setting(0.5)),
                Some(TwoLineRelation::Parallel { .. })
            ),
            "0.2 degrees apart is parallel under a 0.5 degree policy"
        );
        assert!(
            matches!(
                classify_two_lines(&a, &b, ParallelPolicy::from_setting(0.1)),
                Some(TwoLineRelation::Angled { .. })
            ),
            "the same pair is ANGLED under a 0.1 degree policy"
        );
    }

    /// A zero-length line yields no answer rather than a made-up one.
    #[test]
    fn a_degenerate_line_is_refused() {
        let a = line(10.0, 10.0, 10.0, 10.0, 10.0, 10.0);
        let b = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        assert_eq!(classify_two_lines(&a, &b, ParallelPolicy::default()), None);
    }
}

/// Tests for the page-wide picker, over genuinely decomposed content streams
/// rather than hand-built [`PickedLine`]s — this is the layer where "which
/// object did the click land on" is actually decided.
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod page_pick_tests {
    use super::*;
    use crate::content::ContentStream;
    use crate::vector::decompose::{NoXObjects, decompose};
    use crate::vector::geometry::Matrix;

    fn model(src: &[u8]) -> PageObjects {
        let cs = ContentStream::parse(src.to_vec()).unwrap();
        decompose(&cs, Matrix::IDENTITY, &NoXObjects)
    }

    /// A click near one of two separate stroked lines picks THAT line, and
    /// reports which object it came from.
    #[test]
    fn a_click_picks_the_nearest_line_across_objects() {
        // Two horizontal strokes as two separate path objects.
        let m = model(b"10 100 m 200 100 l S 10 300 m 200 300 l S");
        let picked = pick_line_in_page(&m, Point { x: 100.0, y: 302.0 }, 5.0)
            .expect("a click 2 units from the upper line must pick it");
        assert_eq!(
            picked.target,
            HitTarget::Object(1),
            "the SECOND path is the near one"
        );
        assert!((picked.start.y - 300.0).abs() < 1e-9);
        assert!(
            (picked.pick.x - 100.0).abs() < 1e-9,
            "the pick projects onto the segment at the click's x, got {:?}",
            picked.pick
        );
    }

    /// The nearest line wins even when a farther object is drawn first —
    /// the failure this guards is a pick that resolves by content-stream order
    /// and therefore looks random to the operator.
    #[test]
    fn paint_order_does_not_decide_the_pick() {
        // The FAR line is drawn first, the NEAR line second.
        let m = model(b"0 0 m 200 0 l S 0 100 m 200 100 l S");
        let picked =
            pick_line_in_page(&m, Point { x: 50.0, y: 96.0 }, 10.0).expect("within tolerance");
        assert_eq!(
            picked.target,
            HitTarget::Object(1),
            "the nearer line must win regardless of which was painted first"
        );
    }

    /// Nothing within tolerance yields no pick, rather than the least-bad line
    /// on the page.
    #[test]
    fn a_click_in_empty_space_picks_nothing() {
        let m = model(b"10 100 m 200 100 l S");
        assert!(pick_line_in_page(&m, Point { x: 100.0, y: 400.0 }, 5.0).is_none());
    }

    /// A curve is not a line, and clicking one picks nothing rather than its
    /// chord. Dimensioning "the line" of a Bézier would measure something the
    /// drawing does not contain.
    #[test]
    fn clicking_a_curve_picks_nothing() {
        let m = model(b"0 0 m 50 100 150 100 200 0 c S");
        assert!(
            pick_line_in_page(&m, Point { x: 100.0, y: 74.0 }, 12.0).is_none(),
            "a cubic must be skipped, never chorded"
        );
    }

    /// A rectangle's four edges are individually pickable, and clicking near
    /// one picks that edge rather than the whole shape.
    #[test]
    fn an_edge_of_a_rectangle_is_pickable_on_its_own() {
        let m = model(b"100 100 200 50 re S");
        // Near the bottom edge (y = 100).
        let bottom =
            pick_line_in_page(&m, Point { x: 200.0, y: 102.0 }, 5.0).expect("the bottom edge");
        assert!((bottom.start.y - 100.0).abs() < 1e-9 && (bottom.end.y - 100.0).abs() < 1e-9);
        // Near the top edge (y = 150).
        let top = pick_line_in_page(&m, Point { x: 200.0, y: 148.0 }, 5.0).expect("the top edge");
        assert!((top.start.y - 150.0).abs() < 1e-9 && (top.end.y - 150.0).abs() < 1e-9);
    }

    /// End-to-end: two edges of one rectangle, picked by clicking, classify
    /// the way the operator expects — the opposite edges are parallel and the
    /// adjacent ones meet at a right angle. This is the whole feature in
    /// miniature, driven only by click coordinates.
    #[test]
    fn two_clicks_on_a_rectangle_classify_as_the_geometry_demands() {
        let m = model(b"100 100 200 50 re S");
        let bottom = pick_line_in_page(&m, Point { x: 200.0, y: 101.0 }, 5.0).expect("bottom");
        let top = pick_line_in_page(&m, Point { x: 200.0, y: 149.0 }, 5.0).expect("top");
        let left = pick_line_in_page(&m, Point { x: 101.0, y: 125.0 }, 5.0).expect("left");

        match classify_two_lines(&bottom, &top, ParallelPolicy::default()) {
            Some(TwoLineRelation::Parallel { distance }) => {
                assert!(
                    (distance - 50.0).abs() < 1e-6,
                    "the two long edges are 50 apart, got {distance}"
                );
            }
            other => panic!("opposite edges must be parallel, got {other:?}"),
        }
        match classify_two_lines(&bottom, &left, ParallelPolicy::default()) {
            Some(TwoLineRelation::Angled { degrees, .. }) => {
                assert!(
                    (degrees - 90.0).abs() < 1e-6,
                    "adjacent edges meet at a right angle, got {degrees}"
                );
            }
            other => panic!("adjacent edges must be angled, got {other:?}"),
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod override_tests {
    use super::*;

    fn line(sx: f64, sy: f64, ex: f64, ey: f64, px: f64, py: f64) -> PickedLine {
        PickedLine {
            target: HitTarget::Object(0),
            subpath: 0,
            segment: 0,
            start: Point { x: sx, y: sy },
            end: Point { x: ex, y: ey },
            pick: Point { x: px, y: py },
        }
    }

    /// The operator's checkbox beats the measurement, by a wide margin.
    ///
    /// Two lines 30 degrees apart are unambiguously angled by every automatic
    /// reading. Ticking "treat as parallel" must still produce a parallel
    /// relation — otherwise the checkbox is advisory, which is the one thing
    /// an override must never be.
    #[test]
    fn forcing_parallel_beats_the_measurement_entirely() {
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let t = 30f64.to_radians().tan();
        let b = line(0.0, 40.0, 100.0, 100.0f64.mul_add(t, 40.0), 50.0, 40.0);

        assert!(
            matches!(
                classify_two_lines(&a, &b, ParallelPolicy::from_setting(0.5)),
                Some(TwoLineRelation::Angled { .. })
            ),
            "without the override this pair is plainly angled"
        );
        assert!(
            matches!(
                classify_two_lines(&a, &b, ParallelPolicy::from_setting(0.5).forcing_parallel()),
                Some(TwoLineRelation::Parallel { .. })
            ),
            "with the operator's checkbox ticked it must be parallel"
        );
    }

    /// The override does not depend on the global threshold at all.
    ///
    /// Pins that `force_parallel` short-circuits BEFORE the epsilon is read.
    /// A build that ANDed the two would pass the test above (0.5 is a normal
    /// value) and fail here, which is why this case is separate.
    #[test]
    fn forcing_parallel_ignores_the_threshold_even_at_zero() {
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let b = line(0.0, 10.0, 100.0, 60.0, 50.0, 35.0);
        assert!(
            matches!(
                classify_two_lines(
                    &a,
                    &b,
                    ParallelPolicy {
                        epsilon_degrees: 0.0,
                        force_parallel: true
                    }
                ),
                Some(TwoLineRelation::Parallel { .. })
            ),
            "a zero threshold must not defeat an explicit override"
        );
    }

    /// The override does not fake the measurement — the real angle stays
    /// readable, so a shell can disclose what is being overridden.
    #[test]
    fn the_real_angle_remains_available_for_disclosure() {
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        let t = 30f64.to_radians().tan();
        let b = line(0.0, 40.0, 100.0, 100.0f64.mul_add(t, 40.0), 50.0, 40.0);
        let measured = measured_angle_degrees(&a, &b).expect("both lines are real");
        assert!(
            (measured - 30.0).abs() < 1e-6,
            "the measured angle must be reported truthfully, got {measured}"
        );
    }

    /// A forced-parallel pair still reports a real distance, measured at the
    /// pick point — not a fabricated one.
    #[test]
    fn a_forced_parallel_pair_reports_the_distance_at_the_pick() {
        let a = line(0.0, 0.0, 100.0, 0.0, 50.0, 0.0);
        // Diverging line, 40 units above A at the picked x.
        let t = 10f64.to_radians().tan();
        let b = line(
            0.0,
            40.0,
            100.0,
            100.0f64.mul_add(t, 40.0),
            50.0,
            50.0f64.mul_add(t, 40.0),
        );
        match classify_two_lines(&a, &b, ParallelPolicy::from_setting(0.5).forcing_parallel()) {
            Some(TwoLineRelation::Parallel { distance }) => {
                let expected = 50.0f64.mul_add(t, 40.0);
                assert!(
                    (distance - expected).abs() < 1e-6,
                    "expected the perpendicular distance at the pick ({expected}), got {distance}"
                );
            }
            other => panic!("expected Parallel, got {other:?}"),
        }
    }
}
