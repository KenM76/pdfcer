//! ce dimension group edits on [`DimensionsMut`].

use super::*;

impl<H: DimensionHost> DimensionsMut<'_, H> {
    /// Rename a dimension group. One undo entry.
    ///
    /// The group name is operator-facing metadata — it labels the group in a
    /// shell's *Manage dimension groups* surface and appears nowhere on the
    /// page — so **no appearance is regenerated**. That is the whole
    /// difference between this and [`DimensionsMut::set_group_scale`], and it is why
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
    /// `EditError::DimensionGroupNotFound` for an unknown group, plus the
    /// encryption / certification / sidecar guards every dimension verb
    /// carries.
    pub fn rename_dimension_group(
        &mut self,
        group: crate::GroupId,
        name: &str,
    ) -> Result<(), H::Error> {
        Ok(crate::verbs::rename_dimension_group(
            self.session,
            group,
            name,
        )?)
    }

    /// Delete a dimension group, refusing if it still has members.
    ///
    /// The safe door. [`DimensionsMut::delete_dimension_group_with`] is the one that
    /// takes a [`GroupDeletion`] policy — see that type for why the fate of
    /// the members is a decision and not a default.
    ///
    /// # Errors
    ///
    /// `EditError::DimensionGroupNotEmpty` naming the member count, and
    /// everything `delete_dimension_group_with` returns.
    pub fn delete_dimension_group(&mut self, group: crate::GroupId) -> Result<(), H::Error> {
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
    /// - `EditError::DimensionGroupNotFound` — unknown group, or an
    ///   unknown destination for [`GroupDeletion::Reassign`].
    /// - `EditError::DimensionGroupNotEmpty` — members exist and the policy
    ///   is [`GroupDeletion::Refuse`].
    /// - `EditError::DimensionGroupSelfReassign` — reassigning a group's
    ///   members to itself, which would delete the group they were just put
    ///   into.
    /// - The encryption / certification / sidecar guards.
    pub fn delete_dimension_group_with(
        &mut self,
        group: crate::GroupId,
        policy: GroupDeletion,
    ) -> Result<usize, H::Error> {
        Ok(crate::verbs::delete_dimension_group_with(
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
    /// - `EditError::DimensionNotFound` / `EditError::DimensionGroupNotFound`.
    /// - The encryption / certification / sidecar guards.
    pub fn set_dimension_group(
        &mut self,
        dimension: crate::DimensionId,
        group: crate::GroupId,
    ) -> Result<(), H::Error> {
        Ok(crate::verbs::set_dimension_group(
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
    ) -> Result<usize, H::Error> {
        Ok(crate::verbs::set_group_scale(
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
    /// `EditError::DimensionGroupNotHideable` for the measurement.
    ///
    /// # Commits even when nothing changed, deliberately
    ///
    /// Setting a group to the visibility it already has still records one undo
    /// entry, matching [`DimensionsMut::set_dimension_display`] and for its reason: a
    /// TOGGLE whose undo behaviour is sometimes-present is worse than one that
    /// always records. This is the opposite of `EditSession::set_info_field` and
    /// [`DimensionsMut::set_dimension_label`], which are not toggles.
    ///
    /// # Errors
    ///
    /// - `EditError::DimensionGroupNotFound` — no such group. Every sibling
    ///   group verb already refused this; until `Pass 178.0` this one alone
    ///   returned `Ok(true)` for an id that resolved to nothing, so a script
    ///   with a mistyped group got a green exit code.
    /// - `EditError::DimensionGroupNotHideable` — hiding the default group.
    /// - Encryption / enforced-certification / newer-sidecar guards.
    ///
    /// Both refusals happen before any mutation (rule 4).
    pub fn toggle_dimension_layer(
        &mut self,
        group: GroupId,
        visible: bool,
    ) -> Result<bool, H::Error> {
        Ok(crate::verbs::toggle_dimension_layer(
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
    /// Exactly the precedent [`DimensionsMut::set_group_scale`] set: a group exists so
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
    /// `EditError::DimensionGroupNotFound`, plus the encryption,
    /// certification and newer-sidecar guards.
    pub fn set_group_standard(
        &mut self,
        group: GroupId,
        standard: DimStandard,
    ) -> Result<usize, H::Error> {
        Ok(crate::verbs::set_group_standard(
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
    /// [`DimensionsMut::set_group_scale`] already uses for format.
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
    /// `EditError::DimensionGroupNotFound` for an unknown group;
    /// `EditError::InvalidTolerance` for a tolerance that cannot be drawn;
    /// `EditError::MarkupOpacityOutOfRange` for an `opacity` outside
    /// `0.0..=1.0` or not finite;
    /// `EditError::LineTypeScaleOutOfRange` for a `line_type_scale` that
    /// is not finite and positive;
    /// plus the encryption, enforced-certification and newer-sidecar guards
    /// every ce-dimension mutation carries. Every refusal happens before any
    /// mutation.
    pub fn set_group_style(
        &mut self,
        group: GroupId,
        style: crate::GroupStyle,
    ) -> Result<usize, H::Error> {
        Ok(crate::verbs::set_group_style(self.session, group, style)?)
    }

    /// The id of the dimension group called `name`, creating it when the
    /// document has none, and whether it was newly created (`Pass 120.4`,
    /// `Pass 173.1`).
    ///
    /// Matched **by name**, because a [`GroupId`] means nothing in another
    /// document. Two documents that both call a group "Site plan 1:200" are
    /// asserting the same thing about it, and a paste that created a second
    /// group of the same name would give the operator two identical entries in
    /// their group list and no way to tell them apart.
    ///
    /// On a group it CREATES, `scale`, `standard` and `style` are carried
    /// over from the incoming clip, each written only when it differs from a
    /// fresh group's default so an uncalibrated source stamps no redundant
    /// setting. The scale goes with its `format`: a scale without the format
    /// that renders it is half an answer.
    ///
    /// # Why the destination's group wins
    ///
    /// A ce dimension's label is derived from its group's scale. Adopting an
    /// incoming clip's scale into an existing group would silently change the
    /// label of **every ce dimension already in that group** — objects that
    /// were not part of the paste and whose operator did not ask for them to
    /// move. So an existing group is authoritative about its own drawing and
    /// the call returns `false`; the caller discloses that the pasted ce
    /// dimension is measured at this document's scale.
    ///
    /// # Errors
    ///
    /// The refusals of [`Self::add_dimension_group`],
    /// [`Self::set_group_scale`], [`Self::set_group_standard`] and
    /// [`Self::set_group_style`].
    pub fn find_or_create_group_with(
        &mut self,
        name: &str,
        format: &NumberFormat,
        scale: ScaleState,
        standard: DimStandard,
        style: crate::GroupStyle,
    ) -> Result<(GroupId, bool), H::Error> {
        let model = crate::verbs::read_model(self.session.core());
        if let Some(existing) = model.groups().iter().find(|g| g.name == name) {
            return Ok((existing.id, false));
        }
        let id = self.add_dimension_group(name, format.unit)?;
        if scale != ScaleState::NeverSet || *format != format.unit.default_format() {
            self.set_group_scale(id, scale, *format)?;
        }
        if standard != DimStandard::default() {
            self.set_group_standard(id, standard)?;
        }
        if style != crate::GroupStyle::default() {
            self.set_group_style(id, style)?;
        }
        Ok((id, true))
    }
}
