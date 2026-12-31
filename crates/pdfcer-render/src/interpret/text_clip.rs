//! The clip a text object leaves behind (ISO 32000-1 §9.3.6, modes 4–7).

use tiny_skia::{FillRule, Path, PathBuilder, Transform};

use super::{Interpreter, clip_under_mask};
use crate::canvas::Canvas;
use crate::font::GlyphSource;
use crate::text::LoadedFont;

impl Interpreter<'_> {
    /// Intersect the clip with the glyphs a text object showed in a
    /// clipping mode (§9.3.6), then forget them.
    ///
    /// Nonzero winding, after every paint of the object (the caller is
    /// `ET`). No outline shown — only spaces, or no clip-mode glyph at
    /// all — means no clipping, not an empty clip. The device-space
    /// outlines go back to user space through the current CTM so the
    /// clip is recorded the way `W n` records one; a singular CTM leaves
    /// the clip unchanged, painting more rather than blanking the page.
    pub(super) fn apply_text_clip(&mut self, canvas: &mut Canvas<'_>) {
        let Some(path) = self.text_clip.take().and_then(PathBuilder::finish) else {
            return;
        };
        // At deep zoom the f32 inverse would undo the glyphs' exact device
        // placement, so the device outline is intersected as it stands.
        let (path, ctm) = if self.gs.current.ctm64.needs_precise_paths() {
            (Some(path), Transform::identity())
        } else {
            let ctm = self.gs.current.ctm;
            (ctm.invert().and_then(|inv| path.transform(inv)), ctm)
        };
        let Some(user) = path else {
            self.diag.tolerated += 1;
            return;
        };
        clip_under_mask::intersect(
            &mut self.gs.current,
            &user,
            FillRule::Winding,
            ctm,
            canvas,
            &mut self.clip_cache,
            self.edge_aa,
        );
    }
}

/// Count a placed glyph's source (R63) and keep its device outline for
/// a clipping text mode.
pub(super) fn note_placed_glyph(
    it: &mut Interpreter<'_>,
    font: &LoadedFont,
    path: &Path,
    ctm: Transform,
) {
    note_glyph_source(it, font);
    if it.gs.current.text.clips()
        && let Some(device) = path.clone().transform(ctm)
    {
        it.text_clip
            .get_or_insert_with(PathBuilder::new)
            .push_path(&device);
    }
}

/// Count a placed glyph's source (R63).
pub(super) fn note_glyph_source(it: &mut Interpreter<'_>, font: &LoadedFont) {
    // Both bundled and supplied substitutes have exact positions (from
    // `/Widths`); only the shapes differ, and an operator needs to
    // tell pdfcer's guess from their own supplied face.
    match font.source {
        GlyphSource::Bundled => it.diag.glyphs_substituted += 1,
        GlyphSource::Supplied => it.diag.glyphs_supplied += 1,
        GlyphSource::Embedded => {}
    }
}
