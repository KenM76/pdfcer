use super::ObjectsMut;
#[cfg(doc)]
use super::{CommandKind, PaintRefusalReason};
use super::{EditError, PaintOutcome};
use crate::vector::StrokeStyle;
#[cfg(doc)]
use crate::vector::VectorEditError;

impl ObjectsMut<'_> {
    /// Set the **line width, dash pattern and/or constant alpha** of page
    /// paths — one command, one undo entry ([`CommandKind::SetObjectStrokeStyle`]).
    ///
    /// Each path's own bytes are wrapped in `q <w> <d> </GS gs> … Q`, exactly
    /// as [`Self::set_object_paint`] wraps colour, so operators shared with
    /// other objects are never rewritten. The alphas go in one new
    /// `/ExtGState` (`/CA`, `/ca`; ISO 32000-2 §8.4.5, §11.6.4.4) bound in the
    /// page's `/Resources` under a free `pdfcerGS<n>` name; when that
    /// dictionary is shared with other pages a disclosure says so (the entry
    /// is inert there).
    ///
    /// `None` fields are left alone; the values set replace (do not combine
    /// with) the ones in force. The current values are on
    /// [`crate::vector::PathObject`]: `line_width`, `dash`, `stroke_alpha`,
    /// `fill_alpha`.
    ///
    /// With [`StrokeUnits::Page`](crate::vector::StrokeUnits::Page) the width
    /// and dash are points: each path gets them divided by its own
    /// [`PathObject::stroke_scale`](crate::vector::PathObject::stroke_scale),
    /// so one call strokes a selection under mixed CTM scales alike, and
    /// `line_width_pt` reads the value back. A path whose CTM scales its axes
    /// differently gets the geometric mean, and
    /// [`PaintOutcome::disclosures`] says how many did.
    ///
    /// **Images and forms take the opacity only** (pdfcer-gui request G155):
    /// an image or form object whose paint [`StrokeStyle::fades`] is wrapped
    /// in `q </GS gs> … Q` around its `Do` (or inline image) — width and dash
    /// are left out, so a form's own content never inherits them. An image
    /// reads `fill_alpha` (`/ca`; §11.6.4.4, `Do` on an image is a
    /// non-stroking operation); a form starts its content from both. The
    /// values in force are [`crate::vector::ImageObject::fill_alpha`] and
    /// `stroke_alpha`.
    ///
    /// **A second fade reuses the first one's wrapper** (request X125): an
    /// image or form directly inside `q … /pdfcerGS<n> gs <obj> Q`, whose state
    /// holds only `/ca` and `/CA`, has that `gs` pointed at the new state; when
    /// the state outside the wrapper already has the target alphas the `gs`
    /// is taken out instead, with its `q` and `Q` when they hold nothing else,
    /// so fading back to 1 restores the bytes before the first fade. The
    /// `/ExtGState` is added only when some object names it. Other `gs`
    /// operators and the user's own operators inside the wrapper are kept.
    ///
    /// All-or-nothing over the objects: every index is resolved first, and a
    /// text object, or an image or form the style would not change (no alpha
    /// it reads), is reported in [`PaintOutcome::refused`] as
    /// [`PaintRefusalReason::NotAPath`] rather than failing the call; one whose
    /// alphas in force already equal the ones set is refused as
    /// [`PaintRefusalReason::Unchanged`]. An empty
    /// `style` changes nothing and returns the refusals only.
    ///
    /// # Errors
    ///
    /// - [`VectorEditError::InvalidStrokeStyle`] for a negative or non-finite
    ///   width, an alpha outside `0..=1`, or a dash array that is negative or
    ///   all zero (§8.4.3.6).
    /// - [`VectorEditError::ObjectOutOfRange`] for a bad index.
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   and the encryption and certification guards.
    pub fn set_object_stroke_style(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        style: &StrokeStyle,
    ) -> Result<PaintOutcome, EditError> {
        pdfcer_vector::verbs::stroke_style::set_object_stroke_style(
            &mut *self.session,
            page_index,
            object_indices,
            style,
        )
        .map_err(EditError::from)
    }
}
