//! Replay of a recorded transparency layer.

use std::sync::Arc;

use tiny_skia::{Mask, Pixmap, Transform};

use super::{DeviceBounds, MaskBuilder, Op, replay_ops};
use crate::canvas::LayerPaint;

/// Replays `ops` into a transparent buffer the size of `pixmap` (the
/// isolated backdrop of ISO 32000-2 §11.4.7, as `Canvas::layer` allocates
/// it in paint mode), applies `mask` to the result (§11.4.5, export
/// recordings only) and composites it with `paint`.
pub(super) fn replay(
    paint: &LayerPaint,
    ops: &[Op],
    mask: Option<&Arc<Mask>>,
    pixmap: &mut Pixmap,
    masks: &mut MaskBuilder<'_>,
    region: DeviceBounds,
) {
    let Some(mut buf) = Pixmap::new(pixmap.width(), pixmap.height()) else {
        return;
    };
    replay_ops(ops, &mut buf, masks, region);
    if let Some(mask) = mask {
        crate::canvas::apply_mask(&mut buf, mask);
    }
    let paint = tiny_skia::PixmapPaint {
        opacity: paint.opacity.clamp(0.0, 1.0),
        blend_mode: paint.blend,
        quality: tiny_skia::FilterQuality::Nearest,
    };
    // No clip: the contents were already clipped while being drawn.
    pixmap.draw_pixmap(0, 0, buf.as_ref(), &paint, Transform::identity(), None);
}
