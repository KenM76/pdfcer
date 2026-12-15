//! Resizing annotations.

use crate::edit::*;
use pdfcer_vector::verbs::resize::{self as body, ResizeError, ResizeHooks};

impl AnnotationsMut<'_> {
    /// Scale an annotation about `anchor` by `(sx, sy)` (`Pass 151.0`) — the
    /// resize half of [`Self::move_annotation`].
    ///
    /// `anchor` is in **default user space** and the factors are already
    /// computed by the caller, matching `transform_objects`. That split is
    /// deliberate and was asked for: the anchor is a decision the *shell* makes
    /// from which grip was grabbed, and a verb taking a grip name would encode
    /// one shell's affordance in this crate.
    ///
    /// # What scales, and the discriminator behind the defaults
    ///
    /// `/Rect` and every geometry key always. `/RD` by default; `/BS` `/W` not
    /// by default. Both are flags on [`ResizeOptions`] — see that type for the
    /// operator ruling behind offering them at all, and for the test that
    /// explains why the two defaults differ: **is the property a length in the
    /// space being transformed?** An inset is; a line weight is a drafting
    /// convention.
    ///
    /// # The appearance, which is where a resize stops resembling a move
    ///
    /// [`Self::move_annotation`] carries the `/AP` untouched, and that is
    /// exactly right: §12.5.5 makes the placement matrix a pure translation and
    /// the artwork travels 1:1.
    ///
    /// **Under a resize that same mechanism works against you.** The matrix
    /// becomes a scale applied *after* stroking, so the drawn stroke scales
    /// with it **whatever `/BS` `/W` says** — and under a non-uniform scale it
    /// is anisotropic, which no scalar stroke width can express. PDF has one
    /// `w`, not one per axis. A drawing program hit the identical thing in SVG
    /// (Launchpad #1335376, closed **Invalid**) and silently ships the
    /// distorted stroke (ux#339).
    ///
    /// So pdfcer **re-authors the appearance** wherever it drew that appearance
    /// itself — established by rebuilding from the unmodified spec and
    /// comparing BYTES, not by asking whether the dictionary parses — which
    /// makes both stroke-width options exactly satisfiable.
    ///
    /// For a **foreign** `/AP` it does not redraw somebody else's artwork.
    /// Instead it asks whether carrying the appearance would CONTRADICT the
    /// options: a uniform scale with `scale_stroke_width` on is satisfied
    /// exactly by the matrix and proceeds; anything else is **refused by
    /// name** unless [`ResizeOptions::allow_appearance_distortion`] takes the
    /// distortion knowingly. The outcome names which branch ran either way.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`], the certification gate, a non-existent
    /// or non-annotation target, an annotation with no `/Rect`, a widget or ce
    /// dimension (both refused by name — they have verbs that do more), a
    /// non-finite or zero factor, and the un-rebuildable appearance above.
    ///
    /// Also [`EditError::ResizeFixedSizeMarker`], for a `/Text` sticky note or
    /// any annotation whose `/F` sets `NoZoom`: a conforming reader draws
    /// those unscaled and reads `/Rect` as an anchor rather than as a size, so
    /// there is nothing for a factor to scale. That one has **no override** —
    /// see the variant for why `allow_appearance_distortion` would be the
    /// wrong consent to take.
    pub fn resize_annotation(
        &mut self,
        annot_id: ObjId,
        anchor: (f64, f64),
        sx: f64,
        sy: f64,
        opts: &ResizeOptions,
    ) -> Result<AnnotationResize, EditError> {
        let hooks = ResizeHooks {
            is_dimension: &|session: &EditSession, id, annot| {
                matches!(
                    session.delegated_route_for(id, annot),
                    Some(AnnotationDeletionRoute::Dimension)
                )
            },
            three_d_poster: &|session: &EditSession, dict, old, new| {
                session.three_d_poster_rebuild(dict, old, new)
            },
            quad_point_order: self.session.quad_point_order,
        };
        body::resize_annotation(self.session, &hooks, annot_id, anchor, sx, sy, opts)
            .map_err(EditError::from)
    }
}

impl From<ResizeError> for EditError {
    fn from(e: ResizeError) -> Self {
        match e {
            ResizeError::Annot(e) => e.into(),
            ResizeError::MarkupSpec(e) => Self::MarkupSpec(e),
            ResizeError::VariableText(e) => Self::VariableText(e),
            ResizeError::FixedSizeMarker { subtype, why } => {
                Self::ResizeFixedSizeMarker { subtype, why }
            }
            ResizeError::AppearanceNotRebuildable {
                subtype,
                uniform,
                why,
            } => Self::ResizeAppearanceNotRebuildable {
                subtype,
                uniform,
                why,
            },
        }
    }
}
