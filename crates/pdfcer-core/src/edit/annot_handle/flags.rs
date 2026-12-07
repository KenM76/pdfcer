//! Annotation flags, open state and layer.

use crate::edit::*;

impl AnnotationsMut<'_> {
    /// Set an annotation's **`/F` display flags** (ISO 32000-1 §12.5.3
    /// Table 165) — the write half of [`crate::annot::AnnotFlags`].
    ///
    /// # The whole word, deliberately
    ///
    /// This takes the complete flag set rather than per-bit setters. `/F` is
    /// one integer and Table 165's bits interact — `NoView` and `Print`
    /// together mean *prints but is not on screen*, a combination an operator
    /// reaches deliberately — so a per-bit API would let a caller build a
    /// state by a sequence of writes each of which is individually sensible
    /// and whose result is not. Read [`crate::annot::Annotation::flags`],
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
    /// [`EditError::DocumentEncrypted`], the certification gate,
    /// [`EditError::AnnotationNotFound`], [`EditError::NotADictionary`], and
    /// [`EditError::AnnotationMoveWrongVerb`] for a `/Widget`.
    pub fn set_annotation_flags(
        &mut self,
        annot_id: ObjId,
        flags: crate::annot::AnnotFlags,
    ) -> Result<AnnotationFlagsChange, EditError> {
        let (target, _all) = self.session.locate_annotation(annot_id)?;
        let subtype = target.subtype_label();

        if crate::encryption_gate::forbids(&self.session.core.base, &[PermissionBit::Annotate]) {
            return Err(EditError::DocumentEncrypted);
        }
        if target.subtype == b"Widget" {
            return Err(EditError::AnnotationMoveWrongVerb {
                subtype: "form widget".to_owned(),
                use_instead: "edit_widget",
                why: "a widget's /F is written through edit_widget's Visibility, a four-combination type that cannot express a contradictory pair; two writers of one key with different vocabularies is how a field reaches a state its own editor cannot describe",
            });
        }
        self.session.check_certification_for_annotation()?;

        let Some(Object::Dict(dict)) = self.session.value(annot_id) else {
            return Err(EditError::NotADictionary {
                id: annot_id,
                key: "F",
            });
        };
        let mut updated = dict.clone();
        let before = target.flags;
        updated.insert(Name::from(b"F"), Object::Integer(i64::from(flags.0)));

        self.session.commit(Command {
            kind: CommandKind::SetAnnotationFlags,
            objects: vec![ObjectWrite {
                id: annot_id,
                before: self.session.core.state.get(&annot_id).cloned(),
                after: Some(Object::Dict(updated)),
            }],
            removals: Vec::new(),
            trailer: None,
        });

        Ok(AnnotationFlagsChange {
            subtype,
            before,
            after: flags,
        })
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
    /// - [`EditError::DocumentEncrypted`] and the certification gate, as for
    ///   [`Self::set_markup_note`].
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use pdfcer_core::{document::Document, edit::EditSession, object::ObjId};
    /// # fn f(session: &mut EditSession, note: ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let change = session.annotations_mut().set_annotation_open(note, true)?;
    /// assert!(change.annotation_written || change.popup_written);
    /// # Ok(()) }
    /// ```
    pub fn set_annotation_open(
        &mut self,
        annot_id: ObjId,
        open: bool,
    ) -> Result<AnnotationOpenChange, EditError> {
        set_annotation_open(self.session, annot_id, open)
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
    /// - [`EditError::DocumentEncrypted`] and the annotation certification
    ///   gate.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use pdfcer_core::{edit::EditSession, object::ObjId};
    /// # fn f(session: &mut EditSession, note: ObjId, layer: ObjId) -> Result<(), Box<dyn std::error::Error>> {
    /// let change = session.annotations_mut().set_annotation_layer(note, Some(layer))?;
    /// assert!(change.changed);
    /// session.annotations_mut().set_annotation_layer(note, None)?; // off every layer
    /// # Ok(()) }
    /// ```
    pub fn set_annotation_layer(
        &mut self,
        annot_id: ObjId,
        layer: Option<ObjId>,
    ) -> Result<AnnotationLayerChange, EditError> {
        let (target, _all) = self.session.locate_annotation(annot_id)?;
        if crate::encryption_gate::forbids(&self.session.core.base, &[PermissionBit::Annotate]) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification_for_annotation()?;
        if let Some(layer) = layer
            && !self.session.is_registered_layer(layer)
        {
            return Err(EditError::LayerNotFound { id: layer });
        }
        if target.flags.locked() {
            return Err(EditError::AnnotationLocked {
                id: annot_id,
                subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
            });
        }
        let Some(Object::Dict(dict)) = self.session.value(annot_id) else {
            return Err(EditError::NotADictionary {
                id: annot_id,
                key: "OC",
            });
        };
        let before = dict.get(b"OC").and_then(Object::as_reference);
        let with_oc = |d: &Dict| {
            let mut d = d.clone();
            match layer {
                Some(l) => d.insert(Name::from(b"OC"), Object::Reference(l)),
                None => {
                    d.remove(b"OC");
                }
            }
            d
        };
        let mut writes = Vec::new();
        let updated = with_oc(dict);
        if updated != *dict {
            writes.push((annot_id, updated));
        }
        let mut popup_written = false;
        if let Some(popup) = target.popup
            && let Some(Object::Dict(pd)) = self.session.value(popup)
        {
            let updated = with_oc(pd);
            popup_written = true;
            if updated != *pd {
                writes.push((popup, updated));
            }
        }
        let changed = !writes.is_empty();
        if changed {
            let objects = writes
                .into_iter()
                .map(|(id, after)| ObjectWrite {
                    id,
                    before: self.session.core.state.get(&id).cloned(),
                    after: Some(Object::Dict(after)),
                })
                .collect();
            self.session.commit(Command {
                kind: CommandKind::SetAnnotationLayer { annot: annot_id },
                objects,
                removals: Vec::new(),
                trailer: None,
            });
        }
        Ok(AnnotationLayerChange {
            changed,
            subtype: target.subtype_label(),
            before,
            after: layer,
            popup_written,
        })
    }
}

fn set_annotation_open(
    this: &mut EditSession,
    annot_id: ObjId,
    open: bool,
) -> Result<AnnotationOpenChange, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification_for_annotation()?;

    let (target, _all) = this.locate_annotation(annot_id)?;
    let subtype = target.subtype_label();

    let Some(Object::Dict(current)) = this.value(annot_id) else {
        return Err(EditError::NotADictionary {
            id: annot_id,
            key: "Open",
        });
    };
    let mut updated = current.clone();

    // Which objects carry an `/Open` worth writing? The annotation
    // itself only when its subtype HAS one -- Table 172 gives it to
    // `/Text` and Table 183 to `/Popup`, and nothing else in Table 169
    // has the key. Writing it onto a `/Square` would add a key the
    // standard does not define there, which is noise a later reader
    // could mistake for meaning.
    let takes_own_open = matches!(target.subtype.as_slice(), b"Text" | b"Popup");
    let popup_id = updated.get(b"Popup").and_then(Object::as_reference);

    let mut objects = Vec::new();
    let was = {
        let graph = this.graph();
        match updated.get(b"Open").map(|o| graph.resolve(o)) {
            Some(Object::Boolean(v)) => Some(*v),
            _ => None,
        }
    };

    if takes_own_open {
        updated.insert(Name::from(b"Open"), Object::Boolean(open));
        objects.push(ObjectWrite {
            id: annot_id,
            before: this.core.state.get(&annot_id).cloned(),
            after: Some(Object::Dict(updated)),
        });
    }

    let mut popup_written = false;
    if let Some(pid) = popup_id
        && let Some(Object::Dict(popup)) = this.value(pid)
    {
        let mut popup = popup.clone();
        popup.insert(Name::from(b"Open"), Object::Boolean(open));
        objects.push(ObjectWrite {
            id: pid,
            before: this.core.state.get(&pid).cloned(),
            after: Some(Object::Dict(popup)),
        });
        popup_written = true;
    }

    let annotation_written = takes_own_open;
    if objects.is_empty() {
        // Nothing carries the key and nothing was invented. Reported as
        // a no-op rather than refused: asking a shape with no window to
        // open is a reasonable thing for a shell to do over a mixed
        // selection, and a refusal there would make the caller filter by
        // subtype -- which is the copy of this crate's knowledge that
        // `MarkupStyleSupport` exists to prevent.
        return Ok(AnnotationOpenChange {
            annot_id,
            subtype,
            open,
            was,
            annotation_written: false,
            popup_written: false,
        });
    }

    this.commit(Command {
        kind: CommandKind::SetAnnotationOpen,
        objects,
        removals: Vec::new(),
        trailer: None,
    });

    Ok(AnnotationOpenChange {
        annot_id,
        subtype,
        open,
        was,
        annotation_written,
        popup_written,
    })
}
