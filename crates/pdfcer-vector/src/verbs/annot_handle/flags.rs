//! Annotation flags, open state and layer.

use super::*;

impl<H: AnnotHost> AnnotationsMut<'_, H> {
    /// Set an annotation's **`/F` display flags** (ISO 32000-1 §12.5.3
    /// Table 165) — the write half of [`pdfcer_annot::annot::AnnotFlags`].
    ///
    /// # The whole word, deliberately
    ///
    /// This takes the complete flag set rather than per-bit setters. `/F` is
    /// one integer and Table 165's bits interact — `NoView` and `Print`
    /// together mean *prints but is not on screen*, a combination an operator
    /// reaches deliberately — so a per-bit API would let a caller build a
    /// state by a sequence of writes each of which is individually sensible
    /// and whose result is not. Read [`pdfcer_annot::annot::Annotation::flags`],
    /// modify, write back.
    ///
    /// # Refusals
    ///
    /// Encryption and the annotation-aware certification gate, as every
    /// annotation verb takes them. **A widget is refused by name** — a
    /// widget's visibility is `edit_widget`'s [`Visibility`], which writes the
    /// same key through a four-combination type that cannot express a
    /// contradictory pair, and two writers of one key with different
    /// vocabularies is how a form field ends up in a state its own editor
    /// cannot describe.
    ///
    /// **A Locked annotation may still have its flags changed, including to
    /// clear Locked itself.** That is deliberate and it is the only escape
    /// hatch: Table 165's bit 8 restricts *"the annotation"*, and a lock that
    /// could not be undone through the same API that set it would make the
    /// flag a one-way door. The clause is about protecting content from
    /// casual edits, not about sealing a file.
    ///
    /// # Errors
    ///
    /// [`AnnotEditError::DocumentEncrypted`], the certification gate,
    /// [`EditError::AnnotationNotFound`], [`EditError::NotADictionary`], and
    /// [`EditError::AnnotationMoveWrongVerb`] for a `/Widget`.
    pub fn set_annotation_flags(
        &mut self,
        annot_id: ObjId,
        flags: pdfcer_annot::annot::AnnotFlags,
    ) -> Result<AnnotationFlagsChange, H::Error> {
        pdfcer_annot::verbs::set_annotation_flags(self.session, annot_id, flags)
            .map_err(H::Error::from)
    }

    /// Open or close an annotation's pop-up window — `/Open` on the
    /// annotation **and on its `/Popup` companion**, as one undo entry.
    ///
    /// # Why BOTH objects, and why that is not redundancy
    ///
    /// Table 170 gives geometric markup **no `/Open` of its own**: a
    /// `/Square`'s window state exists only on its companion. A `/Text` has
    /// one on itself, and `sticky_note` writes both. So "the state" is a
    /// property of the PAIR, and a verb that set one of them would leave
    /// the two disagreeing on exactly the subtype the operator uses most.
    /// Both are written when both exist; whichever exists is written when
    /// only one does; and [`AnnotationOpenChange`] reports which.
    ///
    /// # What it does NOT do
    ///
    /// It does not create a `/Popup`. An annotation without one has no
    /// window to open, and manufacturing the companion — with a `/Rect` the
    /// caller did not choose — is authoring, not a state change. Such a
    /// call succeeds, writes the annotation's own `/Open` if the subtype
    /// takes one, and says `popup_written: false`.
    ///
    /// # Errors
    ///
    /// - [`EditError::NotADictionary`] — `annot_id` is not an annotation.
    /// - [`EditError::AnnotationNotFound`] — no such annotation on any page.
    /// - [`AnnotEditError::DocumentEncrypted`] and the certification gate, as for
    ///   [`Self::set_markup_note`].
    pub fn set_annotation_open(
        &mut self,
        annot_id: ObjId,
        open: bool,
    ) -> Result<AnnotationOpenChange, H::Error> {
        pdfcer_annot::verbs::set_annotation_open(self.session, annot_id, open)
            .map_err(H::Error::from)
    }

    /// Put an annotation on a layer, move it to another, or take it off
    /// every layer (`layer: None`).
    ///
    /// Writes the annotation's `/OC` (ISO 32000-1 §12.5.2 Table 164) as a
    /// reference to `layer`, an optional content group registered in
    /// `/OCProperties /OCGs`; the annotation then shows, prints and exports
    /// as that layer does (§8.11.3.3). `None` removes `/OC`. Form widgets are
    /// accepted: Table 164 applies to every annotation. A markup
    /// annotation's `/Popup` gets the same `/OC`, so the pair cannot show
    /// and hide separately. An existing `/OC` naming a membership
    /// dictionary is replaced; [`AnnotationLayerChange::before`] reports
    /// what was there. Already on `layer` → `changed: false` and no undo
    /// entry. One undo entry, [`CommandKind::SetAnnotationLayer`].
    ///
    /// # Errors
    ///
    /// - [`EditError::LayerNotFound`] — `layer` is not a registered group.
    /// - [`EditError::AnnotationNotFound`], [`EditError::NotADictionary`].
    /// - [`EditError::AnnotationLocked`] — Table 165 bit 8 forbids changing
    ///   the annotation's properties.
    /// - [`AnnotEditError::DocumentEncrypted`] and the annotation certification
    ///   gate.
    pub fn set_annotation_layer(
        &mut self,
        annot_id: ObjId,
        layer: Option<ObjId>,
    ) -> Result<AnnotationLayerChange, H::Error> {
        pdfcer_annot::verbs::set_annotation_layer(self.session, annot_id, layer)
            .map_err(H::Error::from)
    }
}
