//! Façade-free checks: the shared annotation types work without pdfcer-core.

use pdfcer_annot::style::{BorderDash, Color, Quad};

#[test]
fn device_colour_maps_to_rgb() {
    assert_eq!(Color::Gray(0.5).to_device_rgb(), [0.5, 0.5, 0.5]);
    assert_eq!(Color::Rgb(1.0, 0.0, 0.25).to_device_rgb(), [1.0, 0.0, 0.25]);
}

#[test]
fn border_dash_refuses_meaningless_patterns() {
    assert!(BorderDash::new(vec![0.0, 0.0]).is_none());
    assert!(BorderDash::new(Vec::<f64>::new()).is_none());
    assert!(BorderDash::new(vec![-1.0]).is_none());
    assert_eq!(BorderDash::table_166_default().pattern(), &[3.0]);
}

#[test]
fn counterclockwise_quad_points_read_back_in_reading_order() {
    // §12.5.6.10's counter-clockwise order: ul, ur, lr, ll.
    let q = Quad::from_quad_points(&[0.0, 10.0, 20.0, 10.0, 20.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        (q.ul, q.ur, q.ll, q.lr),
        ((0.0, 10.0), (20.0, 10.0), (0.0, 0.0), (20.0, 0.0))
    );
}
