//! Restyling markup and note annotations.

use crate::edit::*;
use pdfcer_vector::verbs::markup_style::{self, MarkupStyleError};

impl From<MarkupStyleError> for EditError {
    fn from(e: MarkupStyleError) -> Self {
        match e {
            MarkupStyleError::Annot(e) => e.into(),
            MarkupStyleError::MarkupSpec(e) => Self::MarkupSpec(e),
            MarkupStyleError::VariableText(e) => Self::VariableText(e),
            MarkupStyleError::StylePropertyNotApplicable {
                id,
                subtype,
                property,
            } => Self::StylePropertyNotApplicable {
                id,
                subtype,
                property,
            },
            MarkupStyleError::StampLabelEmpty { id } => Self::StampLabelEmpty { id },
            MarkupStyleError::FreeTextIsRichText { id } => Self::FreeTextIsRichText { id },
            MarkupStyleError::FreeTextAppearanceForeign { id } => {
                Self::FreeTextAppearanceForeign { id }
            }
            MarkupStyleError::MarkupOpacityOutOfRange { value } => {
                Self::MarkupOpacityOutOfRange { value }
            }
            MarkupStyleError::BorderEffectIntensityOutOfRange { given } => {
                Self::BorderEffectIntensityOutOfRange { given }
            }
            MarkupStyleError::AnnotationIsCeDimension { id } => {
                Self::AnnotationIsCeDimension { id }
            }
            MarkupStyleError::AnnotationLocked { id, subtype } => {
                Self::AnnotationLocked { id, subtype }
            }
            MarkupStyleError::NotADictionary { id, key } => Self::NotADictionary { id, key },
        }
    }
}

impl AnnotationsMut<'_> {
    /// Restyle an existing **text-bearing** annotation — a sticky note's
    /// icon and colour, a stamp's or free text's colour — keeping its object
    /// identity.
    ///
    /// # Why a separate verb
    ///
    /// [`Self::set_markup_style`] cannot reach a `/Text`: it reads through
    /// [`annot_author::spec_from_dict`], which has no `b"Text"` arm. Without
    /// this verb the only route to a new icon is delete-and-replace, losing
    /// `/M`, the object id and any reply thread.
    ///
    /// # It regenerates the appearance, and must
    ///
    /// R43: pdfcer paints from `/AP` or not at all. Writing `/Name` alone
    /// would leave the note drawing its old icon while the dictionary
    /// claimed otherwise — a file whose two halves disagree, which is the
    /// same defect `Pass 258.1` closed for a `/FreeText`'s words. The
    /// appearance is re-baked from the amended spec through the same
    /// [`annot_author::build_text_annotation`] that authored it.
    ///
    /// # Errors
    ///
    /// - [`EditError::StylePropertyNotApplicable`] — an `icon` on anything
    ///   but a `/Text`.
    /// - [`EditError::FreeTextAppearanceForeign`] /
    ///   [`EditError::FreeTextIsRichText`] — a `/FreeText` pdfcer cannot
    ///   redraw faithfully, unless [`TextAnnotStyle::redraw_as_plain`]; the
    ///   annotation is left unchanged.
    /// - [`EditError::MarkupSpec`] — the subtype is not text-bearing, or its
    ///   spec cannot be read back (`text_spec_from_dict`'s refusals).
    /// - [`EditError::VariableText`] — the amended spec cannot be laid out.
    /// - [`EditError::DocumentEncrypted`], the certification gate,
    ///   [`EditError::NotADictionary`], [`EditError::AppearanceHasStates`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::AnnotationLocked`] — as for [`Self::set_markup_style`].
    pub fn set_text_annot_style(
        &mut self,
        annot_id: ObjId,
        style: &TextAnnotStyle,
    ) -> Result<TextAnnotStyleChange, EditError> {
        markup_style::set_text_annot_style(self.session, annot_id, style).map_err(EditError::from)
    }

    /// Restyle an **existing** markup annotation in place, keeping its
    /// object identity.
    ///
    /// The verb `pdfcer-gui`'s contextual Format tab is built on: an
    /// operator selects a placed markup and changes its colour, interior,
    /// width, opacity or arrowheads. Before this existed the annotation
    /// surface was add and delete with nothing between them.
    ///
    /// # Why this is not delete-and-re-add
    ///
    /// Re-adding produces a *new object*, and an annotation's object
    /// identity is load-bearing in four separate ways that a "change the
    /// colour" button must not quietly break: its `/NM` (§12.5.2 — the
    /// name uniquely identifying it among the page's annotations), its
    /// index in the page's `/Annots` array (which is **paint order**, so
    /// re-adding sends it to the top), its `/M` modification semantics,
    /// and — the one that would actually cost an operator something — any
    /// reply thread hung off it as an `/IRT` target. A button that
    /// silently detaches a reviewer's replies is worse than no button.
    ///
    /// So this rewrites the annotation dictionary the file already has,
    /// and returns the same [`ObjId`] it was given.
    ///
    /// # Why it regenerates the appearance rather than just setting `/C`
    ///
    /// R43: pdfcer paints from `/AP` or not at all. Setting `/C` alone
    /// would leave the appearance stream drawing the old colour, so the
    /// operator's change would be **invisible** while the dictionary
    /// claimed otherwise — a file whose two halves disagree, and a
    /// control that appears to do nothing. Regeneration is also what
    /// Acrobat does, and what §12.5.2's *"annotation handlers may …
    /// provide their own appearances"* anticipates.
    ///
    /// The geometry is **read back out of the annotation's own
    /// dictionary** ([`annot_author::spec_from_dict`]) — `/Vertices`,
    /// `/L`, `/InkList`, `/QuadPoints`, `/Rect`, exactly where §12.5.6
    /// puts it. Nothing is inferred; if the geometry is not there, the
    /// verb refuses rather than invents.
    ///
    /// # What it writes, and how little
    ///
    /// One object in the best case. The regenerated appearance goes back
    /// into the **existing** `/AP` `/N` stream object, so no object is
    /// created, `/Size` does not move, the page's `/Annots` array is not
    /// touched, and (R47) the page content stream is byte-untouched. The
    /// annotation dictionary keeps every key this verb did not set:
    /// `/NM`, `/M`, `/T`, `/Contents`, `/RC`, `/IRT`, `/RT`, `/Popup`,
    /// `/CreationDate`, `/Subj`, `/F`, `/P`, `/StructParent`, `/OC`.
    ///
    /// Two cases write more, both reported in
    /// [`MarkupStyleChange::appearance`]: an annotation with **no** `/AP`
    /// gets one created (it now paints, where R43 meant it did not), and
    /// an `/AP` **shared** with another annotation (§12.5.2 permits
    /// sharing subsidiary objects) is copied rather than rewritten, so
    /// the other annotation keeps what it had.
    ///
    /// # What it discloses (project rule 4)
    ///
    /// Regeneration draws the shape pdfcer models. Anything the file
    /// expressed outside that model — a `/BE` cloudy border, a dashed
    /// `/BS`, an `/RD` inset, an exotic `/LE`, or simply an elaborate
    /// hand-authored appearance — is **gone from the new stream** even
    /// though its dictionary key survives. Each is named in
    /// [`MarkupStyleChange::dropped`]. This is a report, not a gate:
    /// there is no confirmation step in front of it, the edit has
    /// happened, and undo is the escape hatch.
    ///
    /// [`DroppedProperty::ForeignAppearance`] is reported for every
    /// regeneration over an appearance pdfcer did not author, without
    /// trying to judge whether that appearance was elaborate. pdfcer
    /// cannot tell a faithful stroke from a gradient without interpreting
    /// the stream, and reporting "nothing was lost" without checking
    /// would be a claim it has not earned.
    ///
    /// # Errors
    ///
    /// - [`EditError::AnnotationNotFound`] — no page's `/Annots` lists it.
    /// - [`EditError::AnnotationIsCeDimension`] — use
    ///   [`crate::edit::DimensionsMut::set_dimension_style`]; see that variant.
    /// - [`EditError::MarkupSpec`] — an unmodelled subtype (`FreeText`,
    ///   `Stamp`, `Widget`, `Link`, …) or geometry pdfcer will not guess.
    /// - [`EditError::AppearanceHasStates`] — an `/AS`-selected `/AP`.
    /// - [`EditError::AnnotationLocked`] — §12.5.3 Table 165 bit 8.
    /// - [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`] (only on
    ///   the two paths that create an object),
    ///   [`EditError::ObjectNumbersExhausted`],
    ///   [`EditError::NotADictionary`], [`EditError::PageTree`].
    pub fn set_markup_style(
        &mut self,
        annot_id: ObjId,
        style: &MarkupStyle,
    ) -> Result<MarkupStyleChange, EditError> {
        let order = self.session.quad_point_order;
        markup_style::set_markup_style(self.session, order, annot_id, style)
            .map_err(EditError::from)
    }
}
