//! Hostile input: short buffers, absurd shapes and mismatched sizes give an
//! error or an empty answer, never a panic. The inputs are flat buffers, so
//! there is no cyclic structure to feed.

#![allow(clippy::expect_used, clippy::indexing_slicing)]

use pdfcer_model::page_tree::Rect;
use pdfcer_visual_diff::{
    PixelError, PixelFormat, PixelView, Signature, changed_groups, diff_heatmap_rgba, diff_pixels,
    margin_crop,
};

#[test]
fn a_truncated_or_oversized_shape_is_refused() {
    let data = [255_u8; 16];
    assert!(matches!(
        PixelView::rgba8(2, 2, &data[..15]),
        Err(PixelError::BufferTooShort { .. })
    ));
    assert!(matches!(
        PixelView::new(2, 2, 4, PixelFormat::Rgba8, &data),
        Err(PixelError::StrideTooShort { .. })
    ));
    assert!(PixelView::rgba8(u32::MAX, u32::MAX, &data).is_err());
    assert!(PixelView::new(u32::MAX, 2, usize::MAX, PixelFormat::Rgb8, &data).is_err());
}

#[test]
fn empty_views_compare_as_nothing() {
    let e = PixelView::empty();
    let d = diff_pixels(&e, &e, 8).expect("same size");
    assert_eq!((d.pixels, d.changed_pixels, d.changed_region), (0, 0, None));
    assert!(diff_heatmap_rgba(&e, &e, 8).expect("same size").is_empty());
    assert!(changed_groups(&e, &e, 8, 0, 0).is_empty());
    assert!(margin_crop(&e, Rect::from_corners(0.0, 0.0, 10.0, 10.0), 0, 1.0).is_none());
    let sig = Signature::from_pixels(&e);
    assert!(pdfcer_visual_diff::similarity(&sig, &sig) >= 0.0);
}

#[test]
fn different_sizes_are_refused_not_indexed() {
    let (a, b) = ([0_u8; 4 * 4], [0_u8; 2 * 2 * 4]);
    let (va, vb) = (
        PixelView::rgba8(2, 2, &b).expect("sized"),
        PixelView::rgba8(4, 1, &a).expect("sized"),
    );
    assert!(diff_pixels(&va, &vb, 0).is_err());
    assert!(diff_heatmap_rgba(&va, &vb, 0).is_err());
}

#[test]
fn hostile_margins_and_boxes_do_not_panic() {
    let data = [0_u8; 3 * 3 * 4];
    let v = PixelView::rgba8(3, 3, &data).expect("sized");
    for margin in [f64::NAN, f64::INFINITY, -5.0, 1e300] {
        for rotate in [0, 90, 180, 270, 450, u16::MAX] {
            for crop in [
                Rect::from_corners(0.0, 0.0, 0.0, 0.0),
                Rect::from_corners(0.0, 0.0, f64::MAX, f64::MAX),
            ] {
                let _ = margin_crop(&v, crop, rotate, margin);
            }
        }
    }
}

#[test]
fn an_absurd_gap_does_not_allocate_the_world() {
    let data = [0_u8; 4 * 4 * 4];
    let (a, b) = (
        PixelView::rgba8(4, 4, &data).expect("sized"),
        PixelView::rgba8(4, 4, &[255_u8; 4 * 4 * 4]).expect("sized"),
    );
    assert_eq!(changed_groups(&a, &b, 0, u32::MAX, 0).len(), 1);
    assert_eq!(changed_groups(&a, &b, 0, 0, u64::MAX).len(), 0);
}
