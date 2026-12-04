//! Deleting fields and widgets on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// Delete a whole field: every widget, the field dictionary, its
    /// registration, and any grouping node it leaves empty (§3.6.3).
    ///
    /// # One command, for the same reason creation is one
    ///
    /// A field un-listed from `/AcroForm /Fields` but still annotated on a
    /// page is a widget no form owns; annotated nowhere but still registered
    /// is a field with no way to reach it. Either half alone is a document no
    /// undo can repair, so both go in a single [`Command`].
    ///
    /// # Errors
    ///
    /// [`EditError::FieldNotFound`] when nothing bears the name; plus the
    /// encryption and **strict** certification guards — deleting a field is a
    /// structural change to the form, which is precisely what a certification
    /// signature freezes.
    pub fn delete_field(&mut self, fqn: &str) -> Result<FieldDeletion, EditError> {
        let (field, _) = self.session.deletion_preflight(fqn)?;
        let slots = self.session.page_slots()?;

        // Counted BEFORE anything is removed, off the document as it still
        // stands, and deliberately not repaired -- see
        // `FieldDeletion::action_targets_orphaned`. A terminal field has no
        // descendants, so the match is exact rather than prefixed.
        let deleted_name = field.fully_qualified_name.clone();
        let (action_targets_orphaned, _) = self
            .session
            .sweep_action_targets(&|name: &str| name == deleted_name, None);

        let widget_ids: Vec<ObjId> = field
            .widgets
            .iter()
            .filter(|w| !w.merged)
            .map(|w| w.id)
            .collect();
        let objects = self.session.unlist_widgets(&field.widgets, &slots)?;

        let (form_writes, emptied) = self.session.remove_fields_from_form(&[field.id])?;
        let mut objects = objects;
        objects.extend(form_writes);

        // REFUSE before committing if any object about to be removed is a
        // page-tree node. See `refuse_if_in_page_tree`: a fuzzer found a form
        // whose `/Fields` named a `/Page`, and the release build has no
        // postcondition to catch it.
        let doomed: Vec<ObjId> = std::iter::once(field.id)
            .chain(widget_ids.iter().copied())
            .chain(emptied.iter().copied())
            .collect();
        self.session
            .refuse_if_in_page_tree(&format!("the form field {fqn:?}"), &doomed)?;

        // The field dict, its non-merged widgets, and every grouping node the
        // removal emptied. A merged widget IS the field dict, so it is not
        // deleted twice.
        let removals: Vec<Removal> = std::iter::once(field.id)
            .chain(widget_ids.iter().copied())
            .chain(emptied.iter().copied())
            .filter(|id| {
                self.session.core.base.get(*id).is_some()
                    || self.session.core.state.contains_key(id)
            })
            .map(|id| Removal {
                id,
                was_deleted: self.session.core.deleted.contains(&id),
                is_deleted: true,
            })
            .collect();

        self.session.commit(Command {
            kind: CommandKind::DeleteFormField,
            objects,
            removals,
            trailer: None,
        });
        Ok(FieldDeletion {
            widgets_removed: field.widgets.len(),
            field_removed: true,
            selection_cleared: false,
            emptied_parents: emptied.len(),
            action_targets_orphaned,
        })
    }

    /// **What deleting a grouping node would remove** — resolved and
    /// disclosed, with nothing written.
    ///
    /// The companion to [`Self::delete_field_group`], and the reason that
    /// verb is safe to offer at all. Deleting `Personal` removes every
    /// terminal beneath it, and an operator looking at a collapsed tree row
    /// cannot see how many that is or what they are called. This answers
    /// that question against the live session, before anything changes.
    ///
    /// It runs the **same gates** as the deletion — encryption and strict
    /// certification — so a preview never promises a removal the commit
    /// would then refuse. A preview that succeeds where the act fails is
    /// worse than no preview: it invites the operator to confirm something
    /// that cannot happen.
    ///
    /// # Errors
    ///
    /// [`EditError::NotAGroupingNode`] when the name resolves to a
    /// **terminal** field, and [`EditError::FieldNotFound`] when nothing
    /// bears it at all. Two variants rather than one because they are
    /// opposite problems: a wrong verb on a sound document, versus a wrong
    /// name. A terminal is deliberately not redirected to
    /// [`Self::delete_field`] — the two remove different amounts, and
    /// guessing which the caller meant is exactly the sneakiness rule 4
    /// forbids on a destructive verb.
    ///
    /// Plus the encryption and strict certification guards.
    pub fn field_group_deletion_preview(
        &mut self,
        fqn: &str,
    ) -> Result<FieldGroupDeletion, EditError> {
        let (_, preview) = self.session.group_deletion_preflight(fqn)?;
        Ok(preview)
    }

    /// **Delete a grouping node and everything beneath it** as ONE undoable
    /// command.
    ///
    /// # Why this could not just be `delete_field` in a loop
    ///
    /// Three reasons, and the third is the one that would have bitten:
    ///
    /// 1. `delete_field` resolves through the **terminal** field list, so it
    ///    cannot name a grouping node at all — [`EditSession::deletion_preflight`]
    ///    searches `form.fields`, and a pure grouping node is not in it.
    /// 2. A loop would produce N undo entries for one operator gesture. Undo
    ///    would peel the subtree back one field at a time, and a partially
    ///    undone group is a document state the operator never asked for and
    ///    cannot name.
    /// 3. **`R179`'s shape, on a destructive verb.** A loop of
    ///    `delete_field(...)?` that failed halfway would leave the subtree
    ///    half-removed, having reported failure. Unlike the redaction loop
    ///    (`079394f`) there is no argument that the per-entry failures are
    ///    unreachable here, because each iteration re-parses a form the
    ///    previous iteration changed.
    ///
    /// Instead the whole removal set is computed first and committed once.
    /// [`EditSession::remove_fields_from_form`] already takes a slice and already
    /// computes the recursive emptied-parent fixed point **before** any
    /// write, so the grouping nodes — including the named one — are pruned
    /// by the machinery that exists rather than by a second traversal that
    /// could disagree with it.
    ///
    /// # Errors
    ///
    /// As [`Self::field_group_deletion_preview`], which this calls.
    pub fn delete_field_group(&mut self, fqn: &str) -> Result<FieldGroupDeletion, EditError> {
        delete_field_group(self.session, fqn)
    }

    /// Delete ONE widget of a field, by its index in the field's widget list
    /// (§3.6.3's mid-group and last-member rules).
    ///
    /// # The three rules, and which one fires
    ///
    /// 1. **Mid-group.** The widget leaves the field's `/Kids` and its page's
    ///    `/Annots`, and its object is deleted. Remaining members are
    ///    otherwise untouched.
    /// 2. **The deleted widget held the selection.** Its on-state equalled
    ///    the field's `/V`, so `/V` now names a state **no remaining widget
    ///    can display** — a malformed field. `/V` becomes `/Off`, every
    ///    remaining kid's `/AS` becomes `/Off`, and
    ///    [`FieldDeletion::selection_cleared`] says so.
    /// 3. **Last member.** There is no field left to hold, so this becomes
    ///    [`Self::delete_field`] — including its grouping-node prune. The
    ///    same rule for any field type, not a radio special case.
    ///
    /// **No Shape B→A collapse** (R102): a group that falls from three
    /// members to one stays a `/Kids` parent. Collapsing it would rewrite
    /// object identities the operator never asked to change, and the shape is
    /// legal either way.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldNotFound`] when nothing bears the name;
    /// [`EditError::WidgetIndexOutOfRange`] when the field has no such
    /// widget; plus the encryption and strict certification guards.
    pub fn delete_widget(&mut self, fqn: &str, index: usize) -> Result<FieldDeletion, EditError> {
        delete_widget(self.session, fqn, index)
    }

    /// **Cut a form field** — copy it to the field clipboard and delete it,
    /// as ONE undo entry (`Pass 168.0`).
    ///
    /// The field twin of [`EditSession::cut_objects`], and the verb that makes
    /// *move this field to the next cell* one gesture instead of three.
    ///
    /// # Why this is a verb and not "call copy, then call delete"
    ///
    /// The same reason [`EditSession::cut_objects`] is: two commands is two undos
    /// for one gesture, so `Ctrl+X` then `Ctrl+Z` would give the field back
    /// but leave the clipboard changed, or need two presses. The copy half is
    /// `&self` and commits nothing, so this is literally copy-then-delete
    /// with **one** command reaching the undo stack — relabelled
    /// [`CommandKind::CutSelection`] so an undo control says *"undo cut"*.
    ///
    /// The clip is returned rather than stored: pdfcer owns no clipboard
    /// state, and a shell that wants undo to restore the *previous* clip
    /// contents is holding the only stack that could.
    ///
    /// # The copy runs first, and its refusals are the useful ones
    ///
    /// A **signed signature field** is refused here exactly as it is by
    /// [`Forms::copy_field`](super::Forms::copy_field) — and refusing the cut matters more, because a
    /// cut that carried nothing would have *deleted a signature* and left the
    /// operator holding an empty clipboard. Delete it deliberately if that is
    /// what was meant.
    ///
    /// # Errors
    ///
    /// Everything [`Forms::copy_field`](super::Forms::copy_field) raises — [`EditError::FieldNotFound`],
    /// [`EditError::FieldHasNoWidget`],
    /// [`EditError::SignedFieldNotCopyable`], [`EditError::Clip`] — and
    /// everything [`Self::delete_field`] raises, including the encryption and
    /// **strict** certification guards. **The copy runs first**, so a field
    /// that cannot be carried is refused with nothing deleted.
    pub fn cut_field(&mut self, fqn: &str) -> Result<crate::formclip::FieldCut, EditError> {
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        let clip = self.session.forms().copy_field(fqn)?;
        let deletion = self.delete_field(fqn)?;
        // One command; the relabel is the whole point of passing a count of 1.
        let _ = self.session.coalesce_last(1, CommandKind::CutSelection);
        Ok(crate::formclip::FieldCut { clip, deletion })
    }
}

fn delete_field_group(this: &mut EditSession, fqn: &str) -> Result<FieldGroupDeletion, EditError> {
    let (terminals, preview) = this.group_deletion_preflight(fqn)?;
    let slots = this.page_slots()?;

    // Every widget of every terminal, and every terminal's own id. A
    // merged widget IS the field dict (§12.7.3.1's one-widget
    // short-hand), so it must not be listed for deletion twice — the
    // same filter `delete_field` applies, for the same reason.
    let mut widgets: Vec<forms::Widget> = Vec::new();
    let mut widget_ids: Vec<ObjId> = Vec::new();
    let mut field_ids: Vec<ObjId> = Vec::new();
    for field in &terminals {
        field_ids.push(field.id);
        for w in &field.widgets {
            if !w.merged {
                widget_ids.push(w.id);
            }
            widgets.push(w.clone());
        }
    }

    // One page write per page, not one per widget: `unlist_widgets`
    // groups by page because two writes to one page dict computed from
    // the same pre-command state overwrite rather than compose. A
    // subtree spanning pages is exactly the case that makes that bite.
    let mut objects = this.unlist_widgets(&widgets, &slots)?;
    let (form_writes, emptied) = this.remove_fields_from_form(&field_ids)?;
    objects.extend(form_writes);

    // Same guard as `delete_field`, at its own removal set rather than
    // borrowed from it. The two build their sets in different functions,
    // and a guard added to one is exactly the kind of fix that leaves the
    // other broken beside it.
    let doomed: Vec<ObjId> = field_ids
        .iter()
        .copied()
        .chain(widget_ids.iter().copied())
        .chain(emptied.iter().copied())
        .collect();
    this.refuse_if_in_page_tree(&format!("the form field {fqn:?}"), &doomed)?;

    let removals: Vec<Removal> = field_ids
        .iter()
        .copied()
        .chain(widget_ids.iter().copied())
        .chain(emptied.iter().copied())
        .filter(|id| this.core.base.get(*id).is_some() || this.core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: this.core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect();

    this.commit(Command {
        kind: CommandKind::DeleteFormField,
        objects,
        removals,
        trailer: None,
    });

    // `nodes_removed` is reported from what the cascade ACTUALLY emptied,
    // not from the preview's prediction. The two agree today; reporting
    // the prediction would make them agree even on the day they stop.
    //
    // They are two INDEPENDENT derivations of one set — `emptied` is
    // `remove_fields_from_form`'s fixed point over the field ids,
    // `preview.nodes` is a walk of the group tree — so their agreement
    // is a real invariant and worth catching in dev rather than
    // discovering as a wrong number in a disclosure. Not a hard assert:
    // a miscount must not take down an operator's session over a
    // reporting discrepancy when the document edit itself is committed
    // and sound.
    debug_assert_eq!(
        emptied.len(),
        preview.nodes.len(),
        "grouping-node cascade and prediction disagree for {fqn:?}: \
         emptied {:?} vs predicted {:?}",
        emptied.len(),
        preview.nodes,
    );
    // Counted BEFORE the removal, off the document as it still stands,
    // and by PREFIX because a grouping node takes its whole subtree.
    let group_prefix = format!("{fqn}.");
    let (action_targets_orphaned, _) = this.sweep_action_targets(
        &|name: &str| name == fqn || name.starts_with(&group_prefix),
        None,
    );
    // ONE DERIVATION IN, ONE DERIVATION OUT (`Pass 190.0`).
    //
    // This used to be `nodes_removed: emptied.len(), ..preview` — the
    // COUNT from the cascade and the LIST from the prediction, spliced
    // into one struct by a struct-update. Two names for one quantity,
    // filled from two different walks.
    //
    // And the two shells read different ones. `pdfcer` prints
    // `nodes_removed`; `pdfcer-gui` prints `nodes.len() - 1`, with a comment
    // saying it reads the list "so the number and the keys just purged
    // cannot disagree" — reasoning that was exactly right about the hazard
    // and pointed at the wrong field. So the same deletion on the same
    // document reported different numbers depending on which program the
    // operator ran, and `--dry-run` disagreed with the real run on a
    // DESTRUCTIVE verb.
    //
    // The two walks now agree by construction (both keyed by object id),
    // so this could be left as a splice. It is not, because "they agree"
    // is a property of today's code and "there is only one of them" is a
    // property of the type. The list is truncated to the cascade's own
    // membership rather than to its length: a name whose node the cascade
    // did not take must not appear in the list either.
    let mut nodes = preview.nodes;
    if nodes.len() > emptied.len() {
        nodes.truncate(emptied.len());
    }
    let nodes_removed = nodes.len();
    Ok(FieldGroupDeletion {
        nodes,
        nodes_removed,
        action_targets_orphaned,
        ..preview
    })
}

fn delete_widget(
    this: &mut EditSession,
    fqn: &str,
    index: usize,
) -> Result<FieldDeletion, EditError> {
    let (field, _) = this.deletion_preflight(fqn)?;
    let Some(widget) = field.widgets.get(index).cloned() else {
        return Err(EditError::WidgetIndexOutOfRange {
            name: fqn.to_owned(),
            index,
            widgets: field.widgets.len(),
        });
    };

    // Rule 3: the last widget takes the whole field with it. Delegated
    // rather than reimplemented, so the two paths cannot disagree about
    // what "gone" means.
    if field.widgets.len() == 1 {
        return this.forms_mut().delete_field(fqn);
    }

    let slots = this.page_slots()?;
    let mut objects = this.unlist_widgets(std::slice::from_ref(&widget), &slots)?;

    // Rule 2: did this widget hold the field's value?
    let held_selection = match &field.value {
        forms::FieldValue::Name(v) => widget.on_states.iter().any(|s| s == v),
        _ => false,
    };

    // The field dict loses this kid from /Kids, and (rule 2) its /V.
    let Some(Object::Dict(field_dict)) = this.value(field.id) else {
        return Err(EditError::NotADictionary {
            id: field.id,
            key: "Kids",
        });
    };
    let mut updated = field_dict.clone();
    if let Some(Object::Array(kids)) = updated.get(b"Kids").cloned() {
        let pruned: Vec<Object> = kids
            .into_iter()
            .filter(|o| o.as_reference() != Some(widget.id))
            .collect();
        updated.insert(Name::from(b"Kids"), Object::Array(pruned));
    }
    if held_selection {
        updated.insert(Name::from(b"V"), Object::Name(Name::from(b"Off")));
    }
    objects.push(ObjectWrite {
        id: field.id,
        before: this.core.state.get(&field.id).cloned(),
        after: Some(Object::Dict(updated)),
    });

    // Rule 2 continued: every REMAINING kid goes to /Off, because the
    // value they were agreeing with no longer exists.
    if held_selection {
        for w in field.widgets.iter().filter(|w| w.id != widget.id) {
            objects.push(this.set_widget_as(w.id, b"Off")?);
        }
    }

    // Third route, guarded on its own terms. A widget annotation that is
    // ALSO a page is the same collision one level down, and `delete_widget`
    // reaches it without going through either verb above.
    if !widget.merged {
        this.refuse_if_in_page_tree(&format!("the form field {fqn:?}"), &[widget.id])?;
    }

    let removals = if widget.merged {
        // Unreachable (a merged widget is a one-widget field, delegated
        // above); deleting the field dict here would take its siblings.
        Vec::new()
    } else {
        vec![Removal {
            id: widget.id,
            was_deleted: this.core.deleted.contains(&widget.id),
            is_deleted: true,
        }]
    };

    this.commit(Command {
        kind: CommandKind::DeleteFormField,
        objects,
        removals,
        trailer: None,
    });
    Ok(FieldDeletion {
        widgets_removed: 1,
        field_removed: false,
        selection_cleared: held_selection,
        emptied_parents: 0,
        // The field and its name survive, so no action is orphaned.
        action_targets_orphaned: 0,
    })
}
