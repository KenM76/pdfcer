//! ce dimension group edits on [`DimensionsMut`].

use super::DimensionsMut;
use crate::edit::*;

impl DimensionsMut<'_> {
    /// Rename a dimension group. One undo entry.
    ///
    /// The group name is operator-facing metadata — it labels the group in a
    /// shell's *Manage dimension groups* surface and appears nowhere on the
    /// page — so **no appearance is regenerated**. That is the whole
    /// difference between this and [`crate::edit::DimensionsMut::set_group_scale`], and it is why
    /// this verb is cheap: nothing it changes is drawn.
    ///
    /// # Names are not required to be unique, and that is deliberate
    ///
    /// Two groups may share a name. `GroupId` is the identity; the name is a
    /// label. Refusing a duplicate would mean inventing a constraint the
    /// sidecar format does not carry and the operator did not ask for — and
    /// it would refuse a rename that is merely *in progress*, which is
    /// exactly when a shell calls this.
    ///
    /// **The consequence belongs to the shell** and is stated so it is not
    /// discovered: a list showing two identically-named groups is confusing,
    /// and only the shell knows whether to disambiguate, warn, or leave it.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionGroupNotFound`] for an unknown group, plus the
    /// encryption / certification / sidecar guards every dimension verb
    /// carries.
    pub fn rename_dimension_group(
        &mut self,
        group: crate::dimension::GroupId,
        name: &str,
    ) -> Result<(), EditError> {
        Ok(pdfcer_dimension::verbs::rename_dimension_group(
            self.session,
            group,
            name,
        )?)
    }

    /// Delete a dimension group, refusing if it still has members.
    ///
    /// The safe door. [`crate::edit::DimensionsMut::delete_dimension_group_with`] is the one that
    /// takes a [`GroupDeletion`] policy — see that type for why the fate of
    /// the members is a decision and not a default.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionGroupNotEmpty`] naming the member count, and
    /// everything `delete_dimension_group_with` returns.
    pub fn delete_dimension_group(
        &mut self,
        group: crate::dimension::GroupId,
    ) -> Result<(), EditError> {
        // The count is discarded here BECAUSE the default policy refuses a
        // non-empty group -- so a success from this door always means zero
        // members moved, and returning a number that is always 0 would
        // invite a caller to branch on it.
        self.delete_dimension_group_with(group, GroupDeletion::default())?;
        Ok(())
    }

    /// Delete a dimension group, answering the what-about-the-members
    /// question explicitly.
    ///
    /// Returns how many member dimensions were deleted or reassigned.
    /// One undo entry covering the group, its members and every regenerated
    /// appearance — a half-undone group deletion would leave dimensions
    /// pointing at an id that no longer resolves.
    ///
    /// # Errors
    ///
    /// - [`EditError::DimensionGroupNotFound`] — unknown group, or an
    ///   unknown destination for [`GroupDeletion::Reassign`].
    /// - [`EditError::DimensionGroupNotEmpty`] — members exist and the policy
    ///   is [`GroupDeletion::Refuse`].
    /// - [`EditError::DimensionGroupSelfReassign`] — reassigning a group's
    ///   members to itself, which would delete the group they were just put
    ///   into.
    /// - The encryption / certification / sidecar guards.
    pub fn delete_dimension_group_with(
        &mut self,
        group: crate::dimension::GroupId,
        policy: GroupDeletion,
    ) -> Result<usize, EditError> {
        Ok(pdfcer_dimension::verbs::delete_dimension_group_with(
            self.session,
            group,
            policy,
        )?)
    }

    /// Move a placed ce dimension into another group, **re-measuring it**.
    ///
    /// Returns `Ok(())`. One undo entry.
    ///
    /// # This is not a field assignment, and that is the whole of it
    ///
    /// A ce dimension's *appearance* is derived from its group: the scale it
    /// is measured at, the precision and unit it is formatted with, and the
    /// standard it is drawn to all live on the group, not on the dimension
    /// (decision 011 §2.3's cascade). So re-parenting changes what the
    /// dimension **reads**, not merely which list it appears in.
    ///
    /// A version of this verb that wrote `d.group = dest` and stopped would
    /// leave a dimension displaying a measurement its own group disagrees
    /// with — the number would be right for the group it left. The
    /// regeneration goes through the one shared path (R92), so `/Rect`,
    /// `/Contents`, `/Measure` and `/L` all move together.
    ///
    /// # Errors
    ///
    /// - [`EditError::DimensionNotFound`] / [`EditError::DimensionGroupNotFound`].
    /// - The encryption / certification / sidecar guards.
    pub fn set_dimension_group(
        &mut self,
        dimension: crate::dimension::DimensionId,
        group: crate::dimension::GroupId,
    ) -> Result<(), EditError> {
        Ok(pdfcer_dimension::verbs::set_dimension_group(
            self.session,
            dimension,
            group,
        )?)
    }

    /// Set a dimension group's scale + number format and **regenerate every
    /// wired member's baked `/AP`** (the "change the group scale → all member
    /// dimensions update" story, decision 011 §2.3, the Pass 7.1 regenerate
    /// pattern). Returns how many members were regenerated. One undo entry.
    ///
    /// # Errors
    ///
    /// Encryption / enforced-certification guards.
    pub fn set_group_scale(
        &mut self,
        group: GroupId,
        scale: ScaleState,
        format: NumberFormat,
    ) -> Result<usize, EditError> {
        Ok(pdfcer_dimension::verbs::set_group_scale(
            self.session,
            group,
            scale,
            format,
        )?)
    }

    /// Toggle a dimension group's optional-content layer default visibility
    /// (§8.11 `/D` config `/OFF`, Pass 12.M2). Returns the resulting
    /// visibility. One undo entry.
    ///
    /// # The default group is UN-HIDEABLE, and asking is now a REFUSAL
    ///
    /// Every ce dimension falls back to the default group, so a document whose
    /// default layer is off could carry measurements nothing in a layer list
    /// can turn back on (ui-spec §5.3). The rule is old; **saying so is
    /// `Pass 178.0`.** Until then this verb answered `Ok(true)`, committed a
    /// command and wrote an incremental revision -- a success, a bigger file,
    /// an undo entry that undoes nothing visible, and no change. See
    /// [`EditError::DimensionGroupNotHideable`] for the measurement.
    ///
    /// # Commits even when nothing changed, deliberately
    ///
    /// Setting a group to the visibility it already has still records one undo
    /// entry, matching [`crate::edit::DimensionsMut::set_dimension_display`] and for its reason: a
    /// TOGGLE whose undo behaviour is sometimes-present is worse than one that
    /// always records. This is the opposite of [`EditSession::set_info_field`] and
    /// [`crate::edit::DimensionsMut::set_dimension_label`], which are not toggles.
    ///
    /// # Errors
    ///
    /// - [`EditError::DimensionGroupNotFound`] — no such group. Every sibling
    ///   group verb already refused this; until `Pass 178.0` this one alone
    ///   returned `Ok(true)` for an id that resolved to nothing, so a script
    ///   with a mistyped group got a green exit code.
    /// - [`EditError::DimensionGroupNotHideable`] — hiding the default group.
    /// - Encryption / enforced-certification / newer-sidecar guards.
    ///
    /// Both refusals happen before any mutation (rule 4).
    pub fn toggle_dimension_layer(
        &mut self,
        group: GroupId,
        visible: bool,
    ) -> Result<bool, EditError> {
        Ok(pdfcer_dimension::verbs::toggle_dimension_layer(
            self.session,
            group,
            visible,
        )?)
    }

    /// **Set a ce dimension group's drafting standard** and regenerate every
    /// member, as one undoable command (Pass 27.2). Returns how many members
    /// were regenerated.
    ///
    /// # Why every member, immediately
    ///
    /// Exactly the precedent [`crate::edit::DimensionsMut::set_group_scale`] set: a group exists so
    /// that its members agree. A group whose members are drawn to two
    /// different standards is not a group with a setting, it is a group with a
    /// history — and the operator would have to remember which dimensions
    /// predate the change. This is a LARGER visible change than a scale edit
    /// (a scale edit changes numbers; this changes shapes), so the member
    /// count is what a UI should disclose before applying it.
    ///
    /// # The decimal marker rides along, disclosed
    ///
    /// ISO 129-1:2018 cl. 4.1.1 mandates a comma decimal marker (a verified
    /// "shall", and widely violated in practice). Switching to ISO therefore
    /// sets `format.decimal_marker` as a side effect — but it is a normal
    /// field the operator can set back afterwards, not something welded to the
    /// standard. Switching to ANSI restores the point for the same reason.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionGroupNotFound`], plus the encryption,
    /// certification and newer-sidecar guards.
    pub fn set_group_standard(
        &mut self,
        group: GroupId,
        standard: DimStandard,
    ) -> Result<usize, EditError> {
        Ok(pdfcer_dimension::verbs::set_group_standard(
            self.session,
            group,
            standard,
        )?)
    }

    /// **Set a ce dimension GROUP's style defaults** and regenerate every wired
    /// member, as one undoable command (Pass 69.0). Returns how many members
    /// were regenerated.
    ///
    /// # The whole struct, not one property
    ///
    /// The caller passes the complete `GroupStyle` it wants, and it replaces
    /// what was there. A per-property setter API (`set_group_arrow_form`, …)
    /// would grow one method per property, and — worse — would make "clear
    /// this override" a different call from "set it", so a surface would have
    /// two code paths where the operator sees one checkbox. Read the current
    /// value, change the field, pass it back: the shape
    /// [`crate::edit::DimensionsMut::set_group_scale`] already uses for format.
    ///
    /// # Why every wired member regenerates, including the ones that override
    ///
    /// Regenerating a member that overrides the changed property produces
    /// byte-identical output, so the write is free in the diff (R34 compares
    /// before/after). Filtering them out would mean this method needed to know
    /// WHICH properties changed and which members override each of them —
    /// duplicating the cascade's own logic in a second place, where it could
    /// disagree. The cascade decides; this just re-runs it.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionGroupNotFound`] for an unknown group;
    /// [`EditError::InvalidTolerance`] for a tolerance that cannot be drawn;
    /// [`EditError::MarkupOpacityOutOfRange`] for an `opacity` outside
    /// `0.0..=1.0` or not finite;
    /// [`EditError::LineTypeScaleOutOfRange`] for a `line_type_scale` that
    /// is not finite and positive;
    /// plus the encryption, enforced-certification and newer-sidecar guards
    /// every ce-dimension mutation carries. Every refusal happens before any
    /// mutation.
    pub fn set_group_style(
        &mut self,
        group: GroupId,
        style: crate::dimension::GroupStyle,
    ) -> Result<usize, EditError> {
        Ok(pdfcer_dimension::verbs::set_group_style(
            self.session,
            group,
            style,
        )?)
    }
}
