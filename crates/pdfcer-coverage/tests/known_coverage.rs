//! Masks whose coverage is known in closed form.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use pdfcer_coverage::{Accumulator, COORDINATE_LIMIT, CoverageError, DEFAULT_TOLERANCE};

fn mask(w: usize, h: usize, tolerance: f32, draw: impl FnOnce(&mut Accumulator)) -> Vec<u8> {
    let mut acc = Accumulator::new();
    acc.begin(w, h, tolerance).expect("begins");
    draw(&mut acc);
    let mut out = vec![0u8; w * h];
    acc.finish(&mut out).expect("finishes");
    out
}

fn polygon(acc: &mut Accumulator, points: &[(f32, f32)]) {
    acc.move_to(points[0].0, points[0].1);
    for p in &points[1..] {
        acc.line_to(p.0, p.1);
    }
    acc.close();
}

fn rect(acc: &mut Accumulator, (x0, y0, x1, y1): (f32, f32, f32, f32), clockwise: bool) {
    let mut corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    if !clockwise {
        corners.reverse();
    }
    polygon(acc, &corners);
}

/// A circle of four cubic arcs.
fn circle(acc: &mut Accumulator, (cx, cy, r): (f32, f32, f32)) {
    let k = r * 0.552_284_8;
    acc.move_to(cx + r, cy);
    acc.cubic_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
    acc.cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
    acc.cubic_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r);
    acc.cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy);
}

fn ink(mask: &[u8]) -> f64 {
    mask.iter().map(|&v| f64::from(v)).sum::<f64>() / 255.0
}

fn level(area: f32) -> u8 {
    (area * 255.0 + 0.5) as u8
}

/// The length of `[a, b]` inside pixel `i`.
fn overlap(i: usize, a: f32, b: f32) -> f32 {
    (b.min(i as f32 + 1.0) - a.max(i as f32)).max(0.0)
}

#[test]
fn a_rectangle_at_fractional_offsets_covers_each_pixel_by_its_exact_area() {
    // Binary fractions, so every product is exact in f32.
    for (x0, y0, x1, y1) in [
        (1.25, 1.5, 3.75, 2.75),
        (0.0, 0.0, 5.0, 4.0),
        (0.5, 0.125, 0.75, 0.25),
        (2.0, 1.0, 3.0, 2.0),
        (0.875, 0.5, 4.125, 3.5),
    ] {
        for clockwise in [true, false] {
            let got = mask(5, 4, DEFAULT_TOLERANCE, |a| {
                rect(a, (x0, y0, x1, y1), clockwise);
            });
            for j in 0..4 {
                for i in 0..5 {
                    let want = level(overlap(i, x0, x1) * overlap(j, y0, y1));
                    assert_eq!(
                        got[j * 5 + i],
                        want,
                        "pixel ({i},{j}) of {x0},{y0},{x1},{y1}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_triangle_covers_its_area_and_its_known_pixels() {
    // Right triangle (0,0) (4,0) (0,4): area 8. The hypotenuse halves the
    // four diagonal pixels.
    let got = mask(4, 4, DEFAULT_TOLERANCE, |a| {
        polygon(a, &[(0.0, 0.0), (4.0, 0.0), (0.0, 4.0)]);
    });
    for j in 0..4 {
        for i in 0..4 {
            let want = match (i + j).cmp(&3) {
                std::cmp::Ordering::Less => 255,
                std::cmp::Ordering::Equal => 128,
                std::cmp::Ordering::Greater => 0,
            };
            assert_eq!(got[j * 4 + i], want, "pixel ({i},{j})");
        }
    }
    // A scalene triangle crossing several pixels per row: area by shoelace.
    let tri = [(0.7f32, 0.3f32), (18.4, 5.9), (6.2, 15.6)];
    let area = 0.5
        * ((tri[1].0 - tri[0].0) * (tri[2].1 - tri[0].1)
            - (tri[2].0 - tri[0].0) * (tri[1].1 - tri[0].1))
            .abs();
    let got = mask(20, 17, DEFAULT_TOLERANCE, |a| polygon(a, &tri));
    // Each of at most ~60 edge pixels rounds by up to half a level.
    assert!(
        (ink(&got) - f64::from(area)).abs() < 0.13,
        "{} vs {area}",
        ink(&got)
    );
}

#[test]
fn a_hole_stays_empty_and_same_direction_overlap_saturates() {
    let got = mask(8, 8, DEFAULT_TOLERANCE, |a| {
        rect(a, (0.0, 0.0, 8.0, 8.0), true);
        rect(a, (2.0, 2.0, 6.0, 6.0), false);
    });
    for j in 0..8 {
        for i in 0..8 {
            let hole = (2..6).contains(&i) && (2..6).contains(&j);
            assert_eq!(
                got[j * 8 + i],
                if hole { 0 } else { 255 },
                "pixel ({i},{j})"
            );
        }
    }
    // Two clockwise squares overlapping in [2,4]²: winding 2 there is still
    // full coverage, and the union's area is 28.
    let got = mask(6, 6, DEFAULT_TOLERANCE, |a| {
        rect(a, (0.0, 0.0, 4.0, 4.0), true);
        rect(a, (2.0, 2.0, 6.0, 6.0), true);
    });
    assert_eq!(got[2 * 6 + 2], 255);
    assert_eq!(got[3 * 6 + 3], 255);
    assert_eq!(got[5], 0);
    assert!((ink(&got) - 28.0).abs() < 1e-9);
    // The same hole drawn in the outer square's direction is filled.
    let got = mask(8, 8, DEFAULT_TOLERANCE, |a| {
        rect(a, (0.0, 0.0, 8.0, 8.0), true);
        rect(a, (2.0, 2.0, 6.0, 6.0), true);
    });
    assert!(got.iter().all(|&v| v == 255));
}

#[test]
fn curves_are_flattened_within_the_tolerance() {
    let (r, exact) = (20.0f32, std::f64::consts::PI * 400.0);
    let at = |tolerance: f32| ink(&mask(48, 48, tolerance, |a| circle(a, (24.0, 24.0, r))));
    // The four-arc circle itself is within 0.03% of a true one; chords lose
    // at most tolerance × perimeter.
    let perimeter = 2.0 * std::f64::consts::PI * f64::from(r);
    let fine = at(1.0 / 256.0);
    assert!((fine - exact).abs() < 0.6, "fine {fine} vs {exact}");
    for tolerance in [DEFAULT_TOLERANCE, 0.05, 0.5, 2.0] {
        let coarse = at(tolerance);
        assert!(
            coarse <= fine + 0.3,
            "chords lie inside the arc: {coarse} > {fine}"
        );
        assert!(
            fine - coarse <= f64::from(tolerance) * perimeter + 0.3,
            "tolerance {tolerance}: lost {}",
            fine - coarse
        );
    }
    assert!(
        fine - at(2.0) > 5.0,
        "a coarse tolerance uses visibly fewer chords"
    );

    // A quadratic: the parabola segment (0,0) → control (8,16) → (16,0)
    // encloses two thirds of its triangle's area, 2/3 · 128.
    let got = mask(16, 9, DEFAULT_TOLERANCE, |a| {
        a.move_to(0.0, 0.0);
        a.quad_to(8.0, 16.0, 16.0, 0.0);
    });
    assert!((ink(&got) - 256.0 / 3.0).abs() < 0.2, "{}", ink(&got));
}

#[test]
fn geometry_outside_the_mask_is_clipped_exactly() {
    // A square overhanging every side covers everything.
    let got = mask(3, 3, DEFAULT_TOLERANCE, |a| {
        rect(a, (-5.0, -7.5, 9.0, 11.25), true)
    });
    assert!(got.iter().all(|&v| v == 255));
    // Overhanging left and top only.
    let got = mask(3, 2, DEFAULT_TOLERANCE, |a| {
        rect(a, (-4.0, -4.0, 1.5, 1.25), true)
    });
    assert_eq!(got, [255, 128, 0, 64, 32, 0]);
    // A slanted edge entering from the left: the triangle (-2,0) (2,0)
    // (-2,4) keeps only its part right of x = 0, a triangle of area 2.
    let got = mask(4, 4, DEFAULT_TOLERANCE, |a| {
        polygon(a, &[(-2.0, 0.0), (2.0, 0.0), (-2.0, 4.0)]);
    });
    assert!((ink(&got) - 2.0).abs() < 0.02, "{}", ink(&got));
    // Wholly outside, on each side.
    for r in [
        (-9.0, 0.0, -1.0, 3.0),
        (4.0, 0.0, 9.0, 3.0),
        (0.0, -9.0, 3.0, -1.0),
        (0.0, 4.0, 3.0, 9.0),
    ] {
        let got = mask(3, 3, DEFAULT_TOLERANCE, |a| rect(a, r, true));
        assert!(got.iter().all(|&v| v == 0), "{r:?}");
    }
}

#[test]
fn empty_and_degenerate_outlines_give_an_empty_mask() {
    assert!(
        mask(4, 4, DEFAULT_TOLERANCE, |_| {})
            .iter()
            .all(|&v| v == 0)
    );
    let degenerate = mask(4, 4, DEFAULT_TOLERANCE, |a| {
        a.move_to(1.0, 1.0);
        a.close();
        a.move_to(1.0, 2.0);
        a.line_to(3.0, 2.0);
        a.move_to(2.0, 0.5);
        a.line_to(2.0, 3.5);
        a.move_to(1.5, 1.5);
        a.quad_to(1.5, 1.5, 1.5, 1.5);
        a.cubic_to(1.5, 1.5, 1.5, 1.5, 1.5, 1.5);
    });
    assert!(degenerate.iter().all(|&v| v == 0));
    // An unclosed contour is closed by `finish`.
    let open = mask(2, 2, DEFAULT_TOLERANCE, |a| {
        a.move_to(0.0, 0.0);
        a.line_to(2.0, 0.0);
        a.line_to(2.0, 2.0);
        a.line_to(0.0, 2.0);
    });
    assert_eq!(open, [255; 4]);
}

#[test]
fn bad_input_is_refused_and_writes_nothing() {
    let mut acc = Accumulator::new();
    let mut out = [7u8; 4];
    assert_eq!(acc.finish(&mut out), Err(CoverageError::NotBegun));
    assert_eq!(acc.begin(0, 4, 0.1), Err(CoverageError::EmptyMask));
    assert_eq!(acc.begin(4, 0, 0.1), Err(CoverageError::EmptyMask));
    assert_eq!(acc.finish(&mut out), Err(CoverageError::EmptyMask));
    assert_eq!(acc.begin(usize::MAX, 2, 0.1), Err(CoverageError::TooLarge));
    assert_eq!(acc.begin(1 << 25, 1, 0.1), Err(CoverageError::TooLarge));
    for tolerance in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(acc.begin(2, 2, tolerance), Err(CoverageError::BadTolerance));
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        acc.begin(2, 2, 0.1).expect("begins");
        acc.move_to(0.0, 0.0);
        acc.line_to(2.0, bad);
        acc.line_to(0.0, 2.0);
        assert_eq!(acc.finish(&mut out), Err(CoverageError::NonFinite));
    }
    acc.begin(2, 2, 0.1).expect("begins");
    acc.move_to(0.0, 0.0);
    acc.cubic_to(1.0, 1.0, COORDINATE_LIMIT * 2.0, 0.0, 2.0, 2.0);
    assert_eq!(acc.finish(&mut out), Err(CoverageError::OutOfRange));
    acc.begin(2, 2, 0.1).expect("begins");
    assert_eq!(acc.finish(&mut [0u8; 3]), Err(CoverageError::OutputSize));
    assert_eq!(out, [7; 4], "a refused mask leaves the output alone");
    assert!(!CoverageError::NonFinite.to_string().is_empty());
}

#[test]
fn extreme_but_finite_outlines_terminate_with_bounded_coverage() {
    let big = COORDINATE_LIMIT;
    let got = mask(8, 8, 1e-6, |a| {
        a.move_to(-big, -big);
        a.cubic_to(big, -big, -big, big, big, big);
        a.quad_to(-big, 3.0, 4.0, -big);
        a.line_to(4.0, 4.0 + f32::MIN_POSITIVE);
        a.line_to(-big, 4.0);
    });
    assert_eq!(got.len(), 64);
}

#[test]
fn an_accumulator_is_reusable_and_keeps_nothing_between_masks() {
    let mut acc = Accumulator::new();
    let mut first = [0u8; 16];
    acc.begin(4, 4, DEFAULT_TOLERANCE).expect("begins");
    rect(&mut acc, (0.5, 0.5, 3.5, 3.5), true);
    acc.finish(&mut first).expect("finishes");
    let mut small = [9u8; 4];
    acc.begin(2, 2, DEFAULT_TOLERANCE).expect("begins");
    assert_eq!((acc.width(), acc.height()), (2, 2));
    acc.finish(&mut small).expect("finishes");
    assert_eq!(small, [0; 4]);
    let mut again = [0u8; 16];
    acc.begin(4, 4, DEFAULT_TOLERANCE).expect("begins");
    rect(&mut acc, (0.5, 0.5, 3.5, 3.5), true);
    acc.finish(&mut again).expect("finishes");
    assert_eq!(first, again);
    assert_eq!(first[5], 255);
    assert_eq!(first[0], 64);
}
