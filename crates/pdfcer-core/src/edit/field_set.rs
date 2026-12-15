//! Several form fields copied and pasted as one: one shared closure on the
//! way out, one all-or-nothing undo entry on the way in.

use super::{Forms, FormsMut};
use std::collections::BTreeSet;

use super::{EditError, copyable_field};
use crate::formclip::{
    FieldClipSet, FieldSetPasteOutcome, FieldSetPastePolicy, MAX_CLIP_SET_FIELDS,
};
use crate::forms;
use crate::vector::ClipError;
use pdfcer_forms::verbs::paste_field_set::paste_placed;

impl<'a> Forms<'a> {
    /// **Copy several form fields as one clip** (`Pass 587.0`).
    ///
    /// The fields share one object closure, so a font, appearance or action
    /// two of them use travels once ([`FieldClipSet::object_count`]) and
    /// [`FormsMut::paste_fields`] lands it once. A name given twice is copied
    /// once; order is first appearance.
    ///
    /// # Errors
    ///
    /// The same as [`Self::copy_field`], for the first field that fails —
    /// [`EditError::NoInteractiveForm`], [`EditError::FieldNotFound`],
    /// [`EditError::FieldHasNoWidget`], [`EditError::SignedFieldNotCopyable`]
    /// — and [`EditError::Clip`] with `ClipTooLarge` for more than
    /// [`MAX_CLIP_SET_FIELDS`] fields or a closure over the object ceiling.
    pub fn copy_fields(self, fqns: &[&str]) -> Result<FieldClipSet, EditError> {
        let mut seen = BTreeSet::new();
        let wanted: Vec<&str> = fqns.iter().copied().filter(|f| seen.insert(*f)).collect();
        if wanted.len() > MAX_CLIP_SET_FIELDS {
            return Err(ClipError::ClipTooLarge {
                found: wanted.len(),
                limit: MAX_CLIP_SET_FIELDS,
            }
            .into());
        }
        let form =
            forms::parse_acroform(&self.session.graph()).ok_or(EditError::NoInteractiveForm)?;
        let view = self.session.view();
        let mut closure = pdfcer_session::clip::Closure::new(&view);
        let mut fields = Vec::with_capacity(wanted.len());
        for fqn in wanted {
            let field = form
                .field_by_name(fqn)
                .ok_or_else(|| EditError::FieldNotFound {
                    name: fqn.to_owned(),
                })?;
            copyable_field(field, fqn)?;
            fields.push(crate::formclip::build_field_clip(
                &mut closure,
                &view,
                &form,
                field,
            )?);
        }
        Ok(FieldClipSet::new(fields, closure.objects))
    }
}

impl FormsMut<'_> {
    /// **Paste several copied form fields onto a page** as ONE undoable
    /// command, all or nothing (`Pass 587.0`).
    ///
    /// The selection keeps its layout: everything is translated so the
    /// lower-left of [`FieldClipSet::bbox`] lands on `origin` (page user
    /// space, points). Each field then lands exactly as [`Self::paste_field`]
    /// would place it at its translated rectangle.
    ///
    /// - [`FieldSetPastePolicy::NewFields`] creates one field per member. The
    ///   names are the policy's `names` when given (each checked free), else
    ///   chosen here — the source name when free, else
    ///   [`FieldCopyNaming::free_name`] — against the document and the batch
    ///   together; every derived name is disclosed and
    ///   [`FieldSetPasteOutcome::names`] lists them. With `copy_actions`, a calculate script naming another member
    ///   (a quoted literal) is re-pointed at that member's copy, disclosed.
    /// - [`FieldSetPastePolicy::AdditionalWidgets`] adds every copied widget
    ///   to the field bearing its source name here. Radio members are
    ///   committed one after another, so each claims an on-state the group
    ///   and the batch do not already use.
    ///
    /// A font several members' `/DA` name is installed in `/DR` once.
    /// Disclosures are collected into [`FieldSetPasteOutcome::disclosures`],
    /// each sentence once. An empty set pastes nothing and returns an empty
    /// outcome.
    ///
    /// # Errors
    ///
    /// Any refusal of [`Self::paste_field`], for the first member that
    /// refuses; nothing is written and the undo stack is unchanged.
    /// [`EditError::PasteNamesCount`] when `names` is not one per member;
    /// [`EditError::FieldNameTaken`] when a given name is taken or repeated.
    /// [`EditError::SelectionTooLargeForOneUndo`] when the batch needs more
    /// than [`MAX_UNDO_DEPTH`](super::MAX_UNDO_DEPTH) steps.
    pub fn paste_fields(
        &mut self,
        set: &FieldClipSet,
        page_index: usize,
        origin: (f64, f64),
        policy: &FieldSetPastePolicy,
    ) -> Result<FieldSetPasteOutcome, EditError> {
        let Some(bbox) = set.bbox() else {
            return Ok(FieldSetPasteOutcome::empty());
        };
        let delta = (origin.0 - bbox.llx, origin.1 - bbox.lly);
        Ok(paste_placed(
            self.session,
            set,
            &vec![(page_index, delta); set.len()],
            policy,
        )?)
    }

    /// **Paste several copied form fields, each onto its own page**, as ONE
    /// undoable command, all or nothing (`G340`).
    ///
    /// `placements` holds one `(page_index, (dx, dy))` per member, in copy
    /// order: the member lands on that 0-based page, displaced by `(dx, dy)`
    /// points from where it was copied. Members may share a page or each
    /// take a different one. Everything else is [`Self::paste_fields`]: the
    /// same policies, naming, script re-pointing, disclosures and outcome,
    /// and an object several members share is pasted once whatever pages
    /// they land on. Under
    /// [`FieldSetPastePolicy::AdditionalWidgets`] every widget of a member
    /// takes that member's placement.
    ///
    /// ```no_run
    /// # use pdfcer_core::edit::EditSession;
    /// # use pdfcer_core::formclip::FieldSetPastePolicy;
    /// # fn demo(s: &mut EditSession) -> Result<(), pdfcer_core::edit::EditError> {
    /// // A onto page 1 and B onto page 3, each as another widget of its
    /// // field, 10 pt right of and below where it was copied.
    /// let set = s.forms().copy_fields(&["A", "B"])?;
    /// let shift = (10.0, -10.0);
    /// s.forms_mut().paste_fields_each(&set, &[(0, shift), (2, shift)], &FieldSetPastePolicy::AdditionalWidgets)?;
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    ///
    /// [`EditError::PastePlacementsCount`] when `placements` is not one per
    /// member; otherwise those of [`Self::paste_fields`], with a page out of
    /// range refused for the first member placed on it. Nothing is written
    /// and the undo stack is unchanged.
    pub fn paste_fields_each(
        &mut self,
        set: &FieldClipSet,
        placements: &[(usize, (f64, f64))],
        policy: &FieldSetPastePolicy,
    ) -> Result<FieldSetPasteOutcome, EditError> {
        if placements.len() != set.len() {
            return Err(EditError::PastePlacementsCount {
                fields: set.len(),
                placements: placements.len(),
            });
        }
        Ok(paste_placed(self.session, set, placements, policy)?)
    }
}
