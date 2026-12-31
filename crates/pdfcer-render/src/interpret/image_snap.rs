//! [`ImageEdges::Snapped`](crate::ImageEdges::Snapped): an axis-aligned
//! image's unit square rounded to the device pixel grid.

use tiny_skia::{Path, PathBuilder, Rect, Transform};

/// `path` with each device edge under `ctm` rounded to the nearest pixel
/// boundary, mapped back through `ctm`. An axis thinner than one pixel
/// after rounding covers the pixel its centre lies in. `None` when `ctm`
/// is not exactly axis-aligned (upright or a quarter turn) or does not
/// invert; such an image keeps its unsnapped edge.
pub(super) fn snapped(path: &Path, ctm: Transform) -> Option<Path> {
    let upright = ctm.kx == 0.0 && ctm.ky == 0.0;
    let quarter_turn = ctm.sx == 0.0 && ctm.sy == 0.0;
    if !upright && !quarter_turn {
        return None;
    }
    let device = path.bounds().transform(ctm)?;
    let (l, r) = snap_span(device.left(), device.right());
    let (t, b) = snap_span(device.top(), device.bottom());
    PathBuilder::from_rect(Rect::from_ltrb(l, t, r, b)?).transform(ctm.invert()?)
}

/// `[lo, hi]` rounded to whole pixels, at least one wide.
fn snap_span(lo: f32, hi: f32) -> (f32, f32) {
    let (a, b) = (lo.round(), hi.round());
    if b > a {
        (a, b)
    } else {
        let p = (lo + (hi - lo) * 0.5).floor();
        (p, p + 1.0)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)] // Tests fail loudly by design.
mod tests {
    use super::*;

    fn device_rect(ctm: Transform) -> Option<Rect> {
        let unit = PathBuilder::from_rect(Rect::from_ltrb(0.0, 0.0, 1.0, 1.0)?);
        Some(snapped(&unit, ctm)?.transform(ctm)?.bounds())
    }

    #[test]
    fn edges_round_to_the_nearest_pixel_boundary() {
        let r = device_rect(Transform::from_row(10.4, 0.0, 0.0, -3.0, 2.3, 50.6)).expect("upright");
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(r.left(), 2.0) && near(r.right(), 13.0), "{r:?}");
        assert!(near(r.top(), 48.0) && near(r.bottom(), 51.0), "{r:?}");
    }

    #[test]
    fn a_sub_pixel_axis_covers_the_pixel_its_centre_is_in() {
        let r = device_rect(Transform::from_row(20.0, 0.0, 0.0, 0.05, 0.0, 7.3)).expect("upright");
        assert!(
            (r.top() - 7.0).abs() < 1e-3 && (r.bottom() - 8.0).abs() < 1e-3,
            "{r:?}"
        );
    }

    #[test]
    fn a_rotated_image_is_left_alone() {
        assert!(device_rect(Transform::from_row(3.0, 1.0, -1.0, 3.0, 0.0, 0.0)).is_none());
    }

    #[test]
    fn a_quarter_turn_snaps_too() {
        let r =
            device_rect(Transform::from_row(0.0, 2.6, 4.2, 0.0, 1.0, 1.0)).expect("quarter turn");
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(r.left(), 1.0) && near(r.right(), 5.0), "{r:?}");
        assert!(near(r.top(), 1.0) && near(r.bottom(), 4.0), "{r:?}");
    }
}
