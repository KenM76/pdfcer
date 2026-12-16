//! Opacity for any annotation, and colour for the icon-style marker
//! subtypes; the bodies are `pdfcer_vector::verbs::annot_restyle`.

use super::{Annotations, AnnotationsMut};
use super::{EditError, StyleEdit};
use crate::object::ObjId;
use pdfcer_vector::verbs::annot_restyle as verbs;
pub use verbs::{AnnotOpacityChange, MARKER_SUBTYPES, MarkerColor, MarkerStyle, MarkerStyleChange};

impl From<verbs::RestyleError> for EditError {
    fn from(e: verbs::RestyleError) -> Self {
        use verbs::RestyleError as R;
        match e {
            R::Annot(e) => e.into(),
            R::StylePropertyNotApplicable {
                id,
                subtype,
                property,
            } => Self::StylePropertyNotApplicable {
                id,
                subtype,
                property,
            },
            R::AnnotationIsCeDimension { id } => Self::AnnotationIsCeDimension { id },
            R::MarkupOpacityOutOfRange { value } => Self::MarkupOpacityOutOfRange { value },
            R::MarkerAppearanceForeign { id } => Self::MarkerAppearanceForeign { id },
        }
    }
}

impl<'a> Annotations<'a> {
    /// The icon colour of a marker annotation: the value
    /// [`AnnotationsMut::set_marker_style`] writes, read by the rule its drawing uses.
    ///
    /// # Errors
    ///
    /// [`EditError::AnnotationNotFound`], [`EditError::NotADictionary`], and
    /// [`EditError::StylePropertyNotApplicable`] for a subtype outside
    /// [`MARKER_SUBTYPES`].
    pub fn marker_color(self, annot_id: ObjId) -> Result<MarkerColor, EditError> {
        Ok(verbs::marker_color(&self.session.core, annot_id)?)
    }
}

impl AnnotationsMut<'_> {
    /// Set or remove an annotation's **constant opacity** `/CA`
    /// (ISO 32000-2 §12.5.2 Table 166 gives it to every annotation; ISO
    /// 32000-1 Table 170 to markup annotations). One undo entry.
    ///
    /// `/CA` is written to the annotation dictionary only, never into the
    /// appearance stream, so the appearance is not re-baked and its bytes
    /// are untouched. A finite value outside `0.0..=1.0` is clamped and
    /// reported in [`AnnotOpacityChange::clamped`], as
    /// [`super::MarkupStyle::opacity`] does. A call that changes nothing
    /// commits nothing.
    ///
    /// # Errors
    ///
    /// - [`EditError::MarkupOpacityOutOfRange`] for a NaN or infinite value.
    /// - [`EditError::AnnotationLocked`] — Table 165 bit 8.
    /// - [`EditError::AnnotationIsCeDimension`] — a ce dimension's opacity is
    ///   part of its style, set with [`crate::edit::DimensionsMut::set_dimension_style`];
    ///   a `/CA` written here would be dropped at its next regeneration.
    /// - [`EditError::AnnotationNotFound`], [`EditError::NotADictionary`],
    ///   [`EditError::DocumentEncrypted`] and the certification gate.
    pub fn set_annot_opacity(
        &mut self,
        annot_id: ObjId,
        opacity: StyleEdit<f64>,
    ) -> Result<AnnotOpacityChange, EditError> {
        Ok(verbs::set_annot_opacity(self.session, annot_id, opacity)?)
    }

    /// Recolour a **marker** annotation — `/Caret` (§12.5.6.11),
    /// `/FileAttachment` (§12.5.6.15), `/Sound` (§12.5.6.16) or `/Screen`
    /// (§12.5.6.18) — writing `/C` and re-baking its `/AP /N` icon, keeping
    /// its object identity, icon name, symbol and every other key. One undo
    /// entry.
    ///
    /// The appearance on disk is first compared with pdfcer's drawing of
    /// the marker's current colour and icon. A mismatch means another
    /// program drew it; that is refused unless
    /// [`MarkerStyle::redraw_as_plain`], the same contract as
    /// [`super::EditSession::set_text_annot_style`]. A marker with no `/AP` gains
    /// one.
    ///
    /// # Errors
    ///
    /// - [`EditError::StylePropertyNotApplicable`] — not one of
    ///   [`MARKER_SUBTYPES`].
    /// - [`EditError::MarkerAppearanceForeign`] — see above.
    /// - [`EditError::AnnotationRectMissing`], [`EditError::AnnotationLocked`],
    ///   [`EditError::AnnotationNotFound`], [`EditError::NotADictionary`],
    ///   [`EditError::DocumentEncrypted`], the certification gate,
    ///   [`EditError::AppearanceHasStates`] and
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`].
    pub fn set_marker_style(
        &mut self,
        annot_id: ObjId,
        style: &MarkerStyle,
    ) -> Result<MarkerStyleChange, EditError> {
        Ok(verbs::set_marker_style(self.session, annot_id, style)?)
    }
}
