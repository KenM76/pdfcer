//! White-margin detection: the user-space box around everything a render
//! paints, for "remove white margins" crops.
//!
//! The box is **inferred** (project rule 4): a shell applying it must say so,
//! off-canvas, and should state the limits listed on [`margin_crop`].

use pdfcer_model::page_tree::Rect;

use crate::pixels::PixelView;

/// Resolution the margins are measured on, in device pixels per point
/// (144 dpi).
pub const WHITE_MARGIN_SCALE: f32 = 2.0;

/// A pixel whose red, green and blue are all at least this counts as paper.
/// Below 255 so a scanned near-white margin is not mistaken for content.
pub const WHITE_MARGIN_THRESHOLD: u8 = 250;

/// What [`margin_crop`] found on one page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WhiteMarginCrop {
    /// The box around every non-paper pixel, one pixel wider on each side,
    /// in default user space (already mapped back through `/Rotate`).
    pub content: Rect,
    /// `content` grown by the requested margin and clipped to the page's
    /// current crop box: the rectangle to hand to a page-box edit.
    pub crop: Rect,
}

/// Fit a crop to what a render of a page shows, grown by `margin_pt` points.
///
/// `view` is the render of the page's visible region (`crop_box`, turned by
/// `rotate`) at [`WHITE_MARGIN_SCALE`]; the pixel-to-point scale is taken
/// from the view's width, so any scale works. Returns `None` for a view that
/// shows nothing but paper. A negative or non-finite `margin_pt` counts as 0.
///
/// Limits a shell should disclose:
/// - the box is accurate to one render pixel (half a point at the default
///   scale);
/// - a near-white background darker than [`WHITE_MARGIN_THRESHOLD`] (a grey
///   scan, a tinted page) counts as content, so such a page may not shrink
///   at all;
/// - only `crop_box` is searched, so the result never grows the visible
///   region.
///
/// ```
/// use pdfcer_model::page_tree::Rect;
/// use pdfcer_visual_diff::{PixelView, margin_crop};
///
/// let mut px = [255_u8; 10 * 10 * 4];
/// px[(5 * 10 + 5) * 4..][..3].fill(0); // one dark pixel
/// let view = PixelView::rgba8(10, 10, &px)?;
/// let page = Rect::from_corners(0.0, 0.0, 10.0, 10.0);
/// let found = margin_crop(&view, page, 0, 0.0).ok_or("blank")?;
/// assert!(found.content.width() < 10.0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn margin_crop(
    view: &PixelView<'_>,
    crop_box: Rect,
    rotate: u16,
    margin_pt: f64,
) -> Option<WhiteMarginCrop> {
    let margin = if margin_pt.is_finite() && margin_pt > 0.0 {
        margin_pt
    } else {
        0.0
    };
    let extent = ink_extent(view)?;
    let content = extent_to_user(crop_box, rotate, extent, view);
    let grown = Rect::from_corners(
        content.llx - margin,
        content.lly - margin,
        content.urx + margin,
        content.ury + margin,
    );
    let crop = grown.intersection(&crop_box).unwrap_or(content);
    Some(WhiteMarginCrop { content, crop })
}

/// Map a pixel extent, padded by one pixel each side, back to user space.
fn extent_to_user(
    c: Rect,
    rotate: u16,
    (x0, y0, x1, y1): (usize, usize, usize, usize),
    view: &PixelView<'_>,
) -> Rect {
    let (w, h) = (view.width() as usize, view.height() as usize);
    let (x0, y0) = (x0.saturating_sub(1) as f64, y0.saturating_sub(1) as f64);
    let (x1, y1) = (
        x1.saturating_add(1).min(w) as f64,
        y1.saturating_add(1).min(h) as f64,
    );
    let turned = matches!(rotate % 360, 90 | 270);
    let side = if turned { c.height() } else { c.width() };
    let s = if side > 0.0 { w as f64 / side } else { 1.0 };
    let a = device_to_user(c, rotate, s, x0, y0);
    let b = device_to_user(c, rotate, s, x1, y1);
    Rect::from_corners(a.0, a.1, b.0, b.1)
}

/// Bounds `[x0, x1) x [y0, y1)` of the pixels darker than paper, or `None`
/// when every pixel is paper.
fn ink_extent(view: &PixelView<'_>) -> Option<(usize, usize, usize, usize)> {
    let mut extent: Option<(usize, usize, usize, usize)> = None;
    for y in 0..view.height() {
        for x in 0..view.width() {
            let Some(rgb) = view.rgb(x, y) else { continue };
            if rgb.iter().all(|&v| v >= WHITE_MARGIN_THRESHOLD) {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            let (x1, y1) = (x.saturating_add(1), y.saturating_add(1));
            extent = Some(match extent {
                None => (x, y, x1, y1),
                Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x1), d.max(y1)),
            });
        }
    }
    extent
}

/// Map a device pixel (top-left origin, `s` px per point) on a page framed by
/// crop box `c` and turned clockwise by `/Rotate` back to user space.
fn device_to_user(c: Rect, rotate: u16, s: f64, x: f64, y: f64) -> (f64, f64) {
    let (u, v) = (x / s, y / s);
    match rotate % 360 {
        90 => (c.llx + v, c.lly + u),
        180 => (c.urx - u, c.lly + v),
        270 => (c.urx - v, c.ury - u),
        _ => (c.llx + u, c.ury - v),
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // tests build their own buffers
mod tests {
    use super::*;

    #[test]
    fn an_all_paper_buffer_has_no_ink() {
        let data = [255u8, 250, 251, 255].repeat(6);
        let view = PixelView::rgba8(3, 2, &data).unwrap_or(PixelView::empty());
        assert_eq!(ink_extent(&view), None);
    }

    #[test]
    fn ink_extent_is_half_open_around_the_dark_pixels() {
        let dark = [(1, 0), (2, 2)];
        let data: Vec<u8> = (0..4 * 3)
            .flat_map(|i| match dark.contains(&(i % 4, i / 4)) {
                true => [249, 255, 255, 255],
                false => [255; 4],
            })
            .collect();
        let view = PixelView::rgba8(4, 3, &data).unwrap_or(PixelView::empty());
        assert_eq!(ink_extent(&view), Some((1, 0, 3, 3)));
    }

    #[test]
    fn device_to_user_inverts_each_rotation() {
        let c = Rect::from_corners(10.0, 20.0, 110.0, 220.0);
        assert_eq!(device_to_user(c, 0, 1.0, 0.0, 0.0), (10.0, 220.0));
        assert_eq!(device_to_user(c, 90, 1.0, 0.0, 0.0), (10.0, 20.0));
        assert_eq!(device_to_user(c, 180, 1.0, 0.0, 0.0), (110.0, 20.0));
        assert_eq!(device_to_user(c, 270, 1.0, 0.0, 0.0), (110.0, 220.0));
        // One point right, two down, at 2 px per point.
        assert_eq!(device_to_user(c, 0, 2.0, 2.0, 4.0), (11.0, 218.0));
        assert_eq!(device_to_user(c, 90, 2.0, 2.0, 4.0), (12.0, 21.0));
    }
}
