//! Clipping while a soft mask is in force (ISO 32000-1 §8.5.4, §11.6.5.1).
//!
//! The soft mask is multiplied into [`GraphicsState::clip`], so a `gs` with
//! `/SMask /None` (Table 58) lifts it by restoring
//! [`GraphicsState::clip_before_smask`]. The clipping path is a separate
//! graphics-state parameter that the reset leaves alone, so every clip made
//! under the mask is applied to that mask-free copy as well.

use tiny_skia::{FillRule, Path, Transform};

use super::intersect_clip;
use crate::canvas::Canvas;
use crate::clip_cache::ClipCache;
use crate::gstate::GraphicsState;

/// Intersect the clipping path with `path`, in the masked clip and in the
/// mask-free copy kept for the reset.
pub(super) fn intersect(
    state: &mut GraphicsState,
    path: &Path,
    rule: FillRule,
    ctm: Transform,
    canvas: &mut Canvas<'_>,
    cache: &mut ClipCache,
    anti_alias: bool,
) {
    let recording = canvas.exporting() || canvas.caching();
    if !recording && let Some(mask_free) = state.clip_before_smask.take() {
        let masked = std::mem::replace(&mut state.clip, mask_free);
        let masked_bbox = state.clip_bbox.take();
        intersect_clip(state, path, rule, ctm, canvas, cache, anti_alias);
        let mask_free = std::mem::replace(&mut state.clip, masked);
        state.clip_bbox = masked_bbox;
        state.clip_before_smask = Some(mask_free);
    }
    let under = super::clip_rect::RectClip::under(state, path, ctm);
    intersect_clip(state, path, rule, ctm, canvas, cache, anti_alias);
    state.rect_clip = under.map(|u| u.over(state));
}
