//! A fill smaller than an output pixel paints the pixels it touches
//! ([`SubPixelFill`], ISO 32000-1 §10.6.4).

use tiny_skia::{Path, PathBuilder, Rect, Transform};

use crate::font::SubPixelFill;

/// `path` under `ctm`, or — when `mode` is [`SubPixelFill::Touched`],
/// `eligible` (a fill alone, on a raster), and its device bounds narrower
/// than one pixel both ways — the device rectangle of the pixels those
/// bounds touch, under the identity. An output pixel is `grid` raster
/// pixels a side ([`crate::EdgeAntialiasing::pixel_factor`]).
pub(super) fn touched(
    (mode, grid): (SubPixelFill, u32),
    path: Path,
    ctm: Transform,
    eligible: bool,
) -> (Path, Transform) {
    if mode != SubPixelFill::Touched || !eligible {
        return (path, ctm);
    }
    #[allow(clippy::cast_precision_loss)] // The factor is a small constant.
    match pixel_box(&path, ctm, grid.max(1) as f32) {
        Some(rect) => (PathBuilder::from_rect(rect), Transform::identity()),
        None => (path, ctm),
    }
}

fn pixel_box(path: &Path, ctm: Transform, g: f32) -> Option<Rect> {
    let b = path.bounds().transform(ctm)?;
    if !(b.width() < g && b.height() < g) {
        return None;
    }
    let (l, t) = ((b.left() / g).floor(), (b.top() / g).floor());
    // A zero-width edge still touches the pixel it lies in (§10.6.4 NOTE 1).
    let r = (b.right() / g).ceil().max(l + 1.0);
    let bt = (b.bottom() / g).ceil().max(t + 1.0);
    Rect::from_ltrb(l * g, t * g, r * g, bt * g)
}

/// The [`touched`] mode and grid of a render under `policy`.
pub(super) fn mode(policy: &crate::RenderPolicy<'_>) -> (SubPixelFill, u32) {
    let p = policy;
    (p.sub_pixel_fill, p.edge_antialiasing.pixel_factor())
}
