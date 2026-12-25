//! A ce dimension measuring a drawn hole: its rim targets lie on the drawn
//! outline, and the first candidate must still be the ce dimension's, so the
//! pick anchors (pdfcer-gui request G339).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::EditSession;
use pdfcer_core::vector::{
    CeDimensionTarget, Point, SnapCandidate, SnapConfig, SnapKind, snap_candidates_skipping,
};
use pdfcer_dimension::{
    AnchorRole, ArcCondition, DEFAULT_GROUP_ID, DimensionId, DimensionKind, FitCircle,
};
use pdfcer_model::document::Document;
use std::collections::BTreeSet;

/// The circle's Bézier control-point factor, 4(√2 − 1)/3.
const KAPPA: f64 = 0.552_284_749_830_793_4;

/// One US Letter page stroking a circle of `r` about `c` as four Béziers.
fn drawn_circle_pdf(c: Point, r: f64) -> Vec<u8> {
    let k = KAPPA * r;
    let (x, y) = (c.x, c.y);
    let content = format!(
        "{} {y} m {} {} {} {} {x} {} c {} {} {} {} {} {y} c {} {} {} {} {x} {} c {} {} {} {} {} {y} c S",
        x + r,
        x + r,
        y + k,
        x + k,
        y + r,
        y + r,
        x - k,
        y + r,
        x - r,
        y + k,
        x - r,
        x - r,
        y - k,
        x - k,
        y - r,
        y - r,
        x + k,
        y - r,
        x + r,
        y - k,
        x + r,
    );
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> /Contents 4 0 R >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len() + 1
        ),
    ];
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    buf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

/// A page with a hole of `drawn_r` about `c`, and a radius ce dimension of
/// `measured_r` about the same centre.
fn hole(c: Point, drawn_r: f64, measured_r: f64) -> (EditSession, DimensionId) {
    let doc = Document::from_bytes(drawn_circle_pdf(c, drawn_r)).expect("parse");
    let mut s = EditSession::new(doc);
    let kind = DimensionKind::Circular {
        fit: FitCircle {
            center: c,
            radius: measured_r,
            residual: 0.0,
        },
        show_diameter: false,
        show_circle: false,
        leader_angle: 120.0,
        text_distance: None,
        centre_mark: None,
    };
    let (_, id) = s
        .dimensions_mut()
        .add_dimension(0, DEFAULT_GROUP_ID, kind)
        .unwrap();
    (s, id)
}

/// What the shell calls for a pick: the linear tool's query, nothing skipped.
fn pick(s: &mut EditSession, q: Point) -> Vec<SnapCandidate> {
    let model = s.objects_mut().page_objects(0).unwrap();
    let geometry = s
        .objects()
        .page_snap_geometry(0, Some(&model), &BTreeSet::new())
        .unwrap();
    let cfg = SnapConfig::new(3.0).with_from(Some(Point::new(100.0, 100.0)));
    snap_candidates_skipping(q, &cfg, Some(&model), &geometry, &BTreeSet::new())
}

const C: Point = Point::new(306.0, 500.0);

fn rim_min(id: DimensionId) -> Option<CeDimensionTarget> {
    Some(CeDimensionTarget::new(id, false).with_anchor(AnchorRole::Rim(ArcCondition::Min)))
}

/// Would catch: `RimNearest` (rank 9) left below the drawn outline's
/// `SegmentCenterline` (rank 8) on the same point.
#[test]
fn a_rim_pick_on_a_drawn_hole_anchors_first() {
    let (mut s, id) = hole(C, 30.0, 30.0);
    let c = pick(&mut s, Point::new(327.2, 521.2));
    assert_eq!(c[0].kind, SnapKind::RimNearest, "{c:#?}");
    assert_eq!(c[0].ce_dimension, rim_min(id));
    assert!(
        (c[0].point.distance(C) - 30.0).abs() < 1e-9,
        "exact rim point"
    );
    // The drawn outline, which commits without an anchor, is the next step.
    assert_eq!(c[1].kind, SnapKind::SegmentCenterline, "{c:#?}");
    assert_eq!(c[1].ce_dimension, None);
}

/// Would catch: the drawn `Node` (rank 0) keeping the quadrant, or the dedup
/// dropping the ce dimension's `Quadrant` (rank 3) on the identical point.
#[test]
fn a_quadrant_pick_on_a_drawn_hole_anchors_first() {
    let (mut s, id) = hole(C, 30.0, 30.0);
    for (dx, dy) in [(30.0, 0.0), (0.0, 30.0), (-30.0, 0.0), (0.0, -30.0)] {
        let p = Point::new(C.x + dx, C.y + dy);
        let c = pick(&mut s, Point::new(p.x + 0.4, p.y - 0.3));
        assert_eq!(c[0].kind, SnapKind::Quadrant, "{p:?} {c:#?}");
        assert_eq!(c[0].ce_dimension.map(|t| t.id), Some(id));
        assert!(c[0].ce_dimension.unwrap().anchor.is_some(), "{c:#?}");
        // The drawn vertex (a node, or the path's free start/end point).
        assert!(
            matches!(c[1].kind, SnapKind::Node | SnapKind::Endpoint),
            "{c:#?}"
        );
        assert_eq!(c[1].ce_dimension, None);
        assert!(c[1].point.distance(p) < 1e-9);
    }
}

/// Would catch: a coincidence reach that is a constant, too small for the
/// chord sag of a large drawn circle (≈ 0.36 pt at r = 300).
#[test]
fn a_large_drawn_hole_still_anchors_on_its_rim() {
    let big = Point::new(306.0, 396.0);
    let (mut s, id) = hole(big, 300.0, 300.0);
    let t = 50f64.to_radians();
    let q = Point::new(big.x + 300.0 * t.cos(), big.y + 300.0 * t.sin());
    let c = pick(&mut s, q);
    assert_eq!(c[0].ce_dimension, rim_min(id), "{c:#?}");
}

/// Would catch: a reach as wide as the snap tolerance, which would anchor a
/// pick on a drawn circle the ce dimension does not measure.
#[test]
fn a_ce_dimension_one_point_off_the_drawn_circle_does_not_take_it() {
    let (mut s, id) = hole(C, 31.0, 30.0);
    let t = 45f64.to_radians();
    let q = Point::new(C.x + 31.0 * t.cos(), C.y + 31.0 * t.sin());
    let c = pick(&mut s, q);
    assert_eq!(c[0].kind, SnapKind::SegmentCenterline, "{c:#?}");
    assert_eq!(c[0].ce_dimension, None);
    assert!(c.iter().any(|x| x.ce_dimension.map(|t| t.id) == Some(id)));
}
