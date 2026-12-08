//! Changing a page object's fill and stroke paint.

use super::ObjectsMut;
use crate::edit::*;

impl ObjectsMut<'_> {
    /// **Recolour** page objects (`Pass 219.0`), at a consuming shell's
    /// request.
    ///
    /// # `fill` and `stroke` are independent
    ///
    /// `None` leaves that channel alone. A colour is written in the device
    /// space it names (`g`/`rg`/`k`, `G`/`RG`/`K`), so a CMYK or grey path
    /// recoloured in its own space stays in it; an RGB
    /// [`crate::vector::Rgb`] swatch passes as `rgb.into()`. Passing both changes both in one
    /// command and one undo entry; passing neither is a no-op that still
    /// reports which objects it would have refused, so a shell can drive the
    /// control's enabled state without making an edit.
    ///
    /// # What it REFUSES, and why refusing beats converting
    ///
    /// An object whose paint is in a space pdfcer does not decode — a
    /// `/Separation`, `/DeviceN`, `/ICCBased`, `/Indexed` or `/Lab` — is left
    /// alone and reported by name in [`PaintOutcome::refused`].
    ///
    /// A CAD sheet's strokes are frequently named spot inks and the operator's
    /// own drawings are printed. Writing `DeviceRGB` over a named ink would
    /// look right on screen and **destroy the plate**, and it would do so
    /// invisibly, which is the worst combination available. So the refusal is
    /// by name, per object, and the shell decides what to tell the operator.
    ///
    /// Patterns are refused separately (§8.7.3 — a pattern has no colour at
    /// all), because replacing a pattern with a flat colour is a different act
    /// from replacing an ink pdfcer cannot read.
    ///
    /// # The reader is [`Self::page_objects`]
    ///
    /// No separate colour reader ships, because none is needed:
    /// `PathObject::fill_paint` / `stroke_paint` already carry the honest
    /// answer, including `PathPaint::Other` for the spaces this verb refuses.
    /// A shell opens its swatch on `PathPaint::rgb()` and shows the ink's name
    /// when that is `None`.
    ///
    /// # Errors
    ///
    /// - [`EditError::PageOutOfRange`] — no such page.
    /// - [`EditError::VectorEditNoContents`] — the page has nothing to edit.
    /// - A vector-edit error when an index is out of range. Every index is
    ///   resolved BEFORE anything is planned, so a bad one refuses the whole
    ///   call rather than recolouring the prefix that happened to resolve.
    /// - The encryption and certification guards.
    pub fn set_object_paint(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        fill: Option<crate::annot_author::Color>,
        stroke: Option<crate::annot_author::Color>,
    ) -> Result<PaintOutcome, EditError> {
        let this = &mut *self.session;
        let model = this.objects_mut().page_objects(page_index)?;
        let count = model.objects.len();

        let mut accepted: Vec<usize> = Vec::new();
        let mut refused: Vec<PaintRefusal> = Vec::new();
        for &i in object_indices {
            let obj = model
                .objects
                .get(i)
                .ok_or(crate::vector::VectorEditError::ObjectOutOfRange { index: i, count })?;
            match form_paint::paint_refusal(obj, i, fill.is_some(), stroke.is_some()) {
                Some(r) => refused.push(r),
                None => accepted.push(i),
            }
        }

        if accepted.is_empty() {
            return Ok(PaintOutcome {
                changed: Vec::new(),
                refused,
                disclosures: Vec::new(),
            });
        }

        let targets = accepted.clone();
        this.vector_surgery(CommandKind::SetObjectPaint, page_index, |stream, model| {
            let count = model.objects.len();
            let objs = targets
                .iter()
                .map(|&i| {
                    model
                        .objects
                        .get(i)
                        .ok_or(crate::vector::VectorEditError::ObjectOutOfRange { index: i, count })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(crate::vector::plan_recolour(stream, &objs, fill, stroke)?)
        })?;

        Ok(PaintOutcome {
            changed: accepted,
            refused,
            disclosures: Vec::new(),
        })
    }
}
