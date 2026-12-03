//! Façade-free tests: the geometry crate alone, no pdfcer-core.

use pdfcer_geom::geometry::{Matrix, Point};

#[test]
fn a_translation_moves_a_point_and_its_inverse_moves_it_back() {
    let m = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 10.0,
        f: -5.0,
    };
    let p = m.map_point(Point { x: 2.0, y: 3.0 });
    assert_eq!((p.x, p.y), (12.0, -2.0));
    let back = m.inverse().map(|inv| inv.map_point(p));
    assert_eq!(back.map(|q| (q.x, q.y)), Some((2.0, 3.0)));
}
