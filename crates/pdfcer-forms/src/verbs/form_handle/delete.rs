//! Deleting fields and widgets on [`FormsMut`].

use super::prelude::*;
use super::{Forms, FormsHost, FormsMut};

impl<H: FormsHost> FormsMut<'_, H> {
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
    /// `EditError::FieldNotFound` when nothing bears the name; plus the
    /// encryption and **strict** certification guards — deleting a field is a
    /// structural change to the form, which is precisely what a certification
    /// signature freezes.
    pub fn delete_field(&mut self, fqn: &str) -> Result<FieldDeletion, H::Error> {
        crate::verbs::delete_field(self.session, fqn).map_err(Into::into)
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
    /// `EditError::NotAGroupingNode` when the name resolves to a
    /// **terminal** field, and `EditError::FieldNotFound` when nothing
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
    ) -> Result<FieldGroupDeletion, H::Error> {
        crate::verbs::field_group_deletion_preview(self.session, fqn).map_err(Into::into)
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
    /// `remove_fields_from_form` already takes a slice and already
    /// computes the recursive emptied-parent fixed point **before** any
    /// write, so the grouping nodes — including the named one — are pruned
    /// by the machinery that exists rather than by a second traversal that
    /// could disagree with it.
    ///
    /// # Errors
    ///
    /// As [`Self::field_group_deletion_preview`], which this calls.
    pub fn delete_field_group(&mut self, fqn: &str) -> Result<FieldGroupDeletion, H::Error> {
        crate::verbs::delete_field_group(self.session, fqn).map_err(Into::into)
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
    /// `EditError::FieldNotFound` when nothing bears the name;
    /// `EditError::WidgetIndexOutOfRange` when the field has no such
    /// widget; plus the encryption and strict certification guards.
    pub fn delete_widget(&mut self, fqn: &str, index: usize) -> Result<FieldDeletion, H::Error> {
        crate::verbs::delete_widget(self.session, fqn, index).map_err(Into::into)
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
    /// Everything [`Forms::copy_field`](super::Forms::copy_field) raises — `EditError::FieldNotFound`,
    /// `EditError::FieldHasNoWidget`,
    /// `EditError::SignedFieldNotCopyable`, `EditError::Clip` — and
    /// everything [`Self::delete_field`] raises, including the encryption and
    /// **strict** certification guards. **The copy runs first**, so a field
    /// that cannot be carried is refused with nothing deleted.
    pub fn cut_field(&mut self, fqn: &str) -> Result<FieldCut, H::Error> {
        if encryption_forbids(&self.session.core().base, &[PermissionBit::ModifyContents]) {
            return Err(FormEditError::DocumentEncrypted.into());
        }
        let clip = Forms::new(&*self.session).copy_field(fqn)?;
        let deletion = self.delete_field(fqn)?;
        // One command; the relabel is the whole point of passing a count of 1.
        let _ = coalesce(&mut *self.session, 1, CommandKind::CutSelection);
        Ok(FieldCut { clip, deletion })
    }
}

/// What a **cut** did: the clip that was carried, and the deletion that
/// made room for it (`Pass 168.0`).
///
/// Both halves are returned because both carry information the operator
/// needs and neither can be derived from the other. The clip says what is now
/// on the clipboard; the deletion says what leaving cost — a cleared
/// selection value, a pruned grouping node, how many widgets went.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldCut {
    /// The field, on the clipboard. Serialise it with
    /// [`FieldClip::to_bytes`](crate::formclip::FieldClip::to_bytes) to carry it to another document.
    pub clip: crate::formclip::FieldClip,
    /// What removing it did to the form it left, including the disclosures
    /// `delete_field` owes: a `/V` that pointed at a state no remaining
    /// widget could show, and grouping nodes pruned because they became
    /// childless.
    pub deletion: FieldDeletion,
}
