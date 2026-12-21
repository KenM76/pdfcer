//! Page-pair comparison: SSIM, changed-pixel count and bounding box, and a
//! heat-map of where two renders differ.

use crate::pixels::PixelView;
use crate::ssim::structural_similarity;

/// The smallest pixel rectangle holding every changed pixel, origin top-left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChangedRegion {
    /// Left edge, pixels.
    pub x: u32,
    /// Top edge, pixels.
    pub y: u32,
    /// Width, pixels (at least 1).
    pub width: u32,
    /// Height, pixels (at least 1).
    pub height: u32,
}

/// One page's comparison.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PageDiff {
    /// SSIM of the after render against the before, on BT.601 luma; 1.0 is
    /// identical. See [`structural_similarity`].
    pub ssim: f64,
    /// The largest change of any channel at any pixel, 0-255.
    pub max_delta: u8,
    /// Pixels past the threshold.
    pub changed_pixels: u64,
    /// Pixels compared.
    pub pixels: u64,
    /// Where the changed pixels are; `None` when there are none.
    pub changed_region: Option<ChangedRegion>,
}

impl PageDiff {
    /// Whether any pixel moved past the threshold.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.changed_pixels > 0
    }
}

/// The two buffers have different pixel sizes: the page's box changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the page size changed from {before:?} to {after:?} pixels")]
pub struct SizeChanged {
    /// Before, (width, height).
    pub before: (u32, u32),
    /// After, (width, height).
    pub after: (u32, u32),
}

/// Compare two renders of the same page.
///
/// A pixel is changed when its largest red/green/blue difference exceeds
/// `threshold`; alpha is ignored.
///
/// # Errors
///
/// [`SizeChanged`] when the pixel sizes differ.
///
/// ```
/// use pdfcer_visual_diff::{PixelView, diff_pixels};
///
/// let a = [255_u8; 4 * 4 * 4];
/// let mut b = a;
/// b[0] = 0;
/// let (va, vb) = (PixelView::rgba8(4, 4, &a)?, PixelView::rgba8(4, 4, &b)?);
/// let d = diff_pixels(&va, &vb, 8)?;
/// assert_eq!(d.changed_pixels, 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn diff_pixels(
    before: &PixelView<'_>,
    after: &PixelView<'_>,
    threshold: u8,
) -> Result<PageDiff, SizeChanged> {
    same_size(before, after)?;
    let w = before.width().max(1);
    let (mut max_delta, mut changed) = (0_u8, 0_u64);
    let mut bounds: Option<(u32, u32, u32, u32)> = None;
    for (i, d) in deltas(before, after).enumerate() {
        max_delta = max_delta.max(d);
        if d > threshold {
            changed = changed.saturating_add(1);
            let i = u32::try_from(i).unwrap_or(u32::MAX);
            let (x, y) = (i.checked_rem(w).unwrap_or(0), i.checked_div(w).unwrap_or(0));
            bounds = Some(bounds.map_or((x, y, x, y), |(x0, y0, x1, y1)| {
                (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
            }));
        }
    }
    let rgb = |v: &PixelView<'_>| -> Vec<u8> { v.pixels().flatten().collect() };
    let ssim = structural_similarity(
        &rgb(before),
        &rgb(after),
        before.width(),
        before.height(),
        3,
    )
    .unwrap_or(1.0);
    Ok(PageDiff {
        ssim,
        max_delta,
        changed_pixels: changed,
        pixels: u64::from(before.width()).saturating_mul(u64::from(before.height())),
        changed_region: bounds.map(|(x0, y0, x1, y1)| ChangedRegion {
            x: x0,
            y: y0,
            width: x1.saturating_sub(x0).saturating_add(1),
            height: y1.saturating_sub(y0).saturating_add(1),
        }),
    })
}

/// A picture of where two renders differ, as tightly packed opaque RGBA8
/// (`width * height * 4` bytes): the after render washed out to light grey,
/// with every pixel past `threshold` painted red, more opaque the larger the
/// change.
///
/// # Errors
///
/// [`SizeChanged`] when the pixel sizes differ.
pub fn diff_heatmap_rgba(
    before: &PixelView<'_>,
    after: &PixelView<'_>,
    threshold: u8,
) -> Result<Vec<u8>, SizeChanged> {
    same_size(before, after)?;
    let mut out = Vec::new();
    for (px, d) in after.pixels().zip(deltas(before, after)) {
        let [r, g, b] = px;
        let luma = u32::from(r)
            .saturating_mul(299)
            .saturating_add(u32::from(g).saturating_mul(587))
            .saturating_add(u32::from(b).saturating_mul(114))
            .checked_div(1000)
            .unwrap_or(0);
        let grey = luma.checked_div(4).unwrap_or(0).saturating_add(191);
        let t = if d > threshold {
            u32::from(d.max(64))
        } else {
            0
        };
        let mix = |to: u32| {
            let mixed = grey
                .saturating_mul(255_u32.saturating_sub(t))
                .saturating_add(to.saturating_mul(t));
            u8::try_from(mixed.checked_div(255).unwrap_or(0)).unwrap_or(u8::MAX)
        };
        out.extend_from_slice(&[mix(255), mix(0), mix(0), 255]);
    }
    Ok(out)
}

fn same_size(a: &PixelView<'_>, b: &PixelView<'_>) -> Result<(), SizeChanged> {
    if (a.width(), a.height()) == (b.width(), b.height()) {
        Ok(())
    } else {
        Err(SizeChanged {
            before: (a.width(), a.height()),
            after: (b.width(), b.height()),
        })
    }
}

/// Per pixel, the largest R/G/B change.
fn deltas<'a>(a: &'a PixelView<'a>, b: &'a PixelView<'a>) -> impl Iterator<Item = u8> + 'a {
    a.pixels()
        .zip(b.pixels())
        .map(|([r, g, b], [r2, g2, b2])| r.abs_diff(r2).max(g.abs_diff(g2)).max(b.abs_diff(b2)))
}
