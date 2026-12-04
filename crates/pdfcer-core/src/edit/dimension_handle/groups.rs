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
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification()?;
        self.session.check_dimension_sidecar()?;
        let mut model = self.session.read_dimension_model();
        let Some(g) = model.group_mut(group) else {
            return Err(EditError::DimensionGroupNotFound { id: group.0 });
        };
        g.name = name.to_owned();
        let catalog_write = self.session.catalog_dimension_write(&model)?;
        self.session.commit(Command {
            kind: CommandKind::RenameDimensionGroup,
            objects: vec![catalog_write],
            removals: Vec::new(),
            trailer: None,
        });
        Ok(())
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
        delete_dimension_group_with(self.session, group, policy)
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
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification()?;
        self.session.check_dimension_sidecar()?;
        let mut model = self.session.read_dimension_model();
        if model.group(group).is_none() {
            return Err(EditError::DimensionGroupNotFound { id: group.0 });
        }
        let Some(d) = model.dimension_mut(dimension) else {
            return Err(EditError::DimensionNotFound { id: dimension.0 });
        };
        d.group = group;

        let wired: Vec<crate::dimension::DimensionId> = model
            .dimension(dimension)
            .filter(|d| d.annot.is_some() && d.ap.is_some())
            .map(|d| d.id)
            .into_iter()
            .collect::<Vec<_>>();
        let mut objects = self.session.regenerate_dimension_writes(&model, &wired)?;
        let catalog_write = self.session.catalog_dimension_write(&model)?;
        objects.push(catalog_write);
        self.session.commit(Command {
            kind: CommandKind::SetDimensionGroup,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(())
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
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification()?;

        self.session.check_dimension_sidecar()?;
        check_storable(Some(format.fraction))?;
        let mut model = self.session.read_dimension_model();

        // R235 instance 4 (`Pass 178.2`). `DimensionModel::set_group_scale`
        // is documented "No-op for an unknown group" -- a pure-model setter
        // returning `()`, so it cannot refuse -- and this verb called it
        // without checking. Measured: `group-set-scale --group 99` printed a
        // success line naming group 99 and changed nothing.
        //
        // Every sibling already refused (`set_group_style`,
        // `set_group_standard`, `rename_dimension_group`,
        // `delete_dimension_group_with`, `toggle_dimension_layer` since
        // `Pass 178.0`); this one alone did not, which is the same
        // inconsistency the layer toggle had.
        if model.group(group).is_none() {
            return Err(EditError::DimensionGroupNotFound { id: group.0 });
        }
        model.set_group_scale(group, scale, format);

        // Regeneration goes through the ONE shared path (R92). This used to
        // rewrite the annotation inline, and touched only `/Rect`,
        // `/Contents` and `/Measure` — correct for a scale change, where the
        // geometry does not move, and silently wrong for anything that DOES
        // move it, because `/L` (the measured line, §12.5.6.7) would keep its
        // old endpoints. Pass 25.5's move needs `/L` rewritten, and having two
        // regenerators disagreeing about which keys authoring owns is exactly
        // how that kind of staleness survives review.
        let members: Vec<DimensionId> = model
            .members(group)
            .filter(|d| d.annot.is_some() && d.ap.is_some())
            .map(|d| d.id)
            .collect();
        let mut objects = self.session.regenerate_dimension_writes(&model, &members)?;

        let catalog_write = self.session.catalog_dimension_write(&model)?;
        objects.push(catalog_write);
        self.session.commit(Command {
            kind: CommandKind::SetGroupScale {
                members: members.len(),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(members.len())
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
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification()?;
        self.session.check_dimension_sidecar()?;
        let mut model = self.session.read_dimension_model();

        // TWO REFUSALS THIS VERB DID NOT HAVE (`Pass 178.0`), both before
        // anything is written (rule 4).
        //
        // `DimensionModel::set_group_visible` answers `true` for BOTH of these
        // cases -- an un-hideable default group and an id that resolves to no
        // group at all -- because it is a pure-model setter with no way to
        // report anything but the resulting visibility. This verb passed that
        // `true` back as `Ok(true)`, committed a command, and wrote an
        // incremental revision, so an operator got a success, a larger file
        // and no change.
        //
        // The unknown-group half was also an INCONSISTENCY: every sibling
        // group verb -- `rename_dimension_group`, `set_group_scale`,
        // `set_group_standard`, `set_group_style`,
        // `delete_dimension_group_with` -- refuses an unknown id by name. A
        // script that mistyped a group id got a green exit code from this one
        // alone.
        if model.group(group).is_none() {
            return Err(EditError::DimensionGroupNotFound { id: group.0 });
        }
        if group == crate::dimension::DEFAULT_GROUP_ID && !visible {
            return Err(EditError::DimensionGroupNotHideable { id: group.0 });
        }

        let result = model.set_group_visible(group, visible);
        let catalog_write = self.session.catalog_dimension_write(&model)?;
        self.session.commit(Command {
            kind: CommandKind::ToggleDimensionLayer { visible: result },
            objects: vec![catalog_write],
            removals: Vec::new(),
            trailer: None,
        });
        Ok(result)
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
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification()?;
        self.session.check_dimension_sidecar()?;

        let mut model = self.session.read_dimension_model();
        let Some(g) = model.group_mut(group) else {
            return Err(EditError::DimensionGroupNotFound { id: group.0 });
        };
        g.standard = standard;
        g.format.decimal_marker = match standard {
            DimStandard::Ansi => crate::dimension::DecimalMarker::Point,
            DimStandard::Iso => crate::dimension::DecimalMarker::Comma,
        };

        let members: Vec<DimensionId> = model
            .members(group)
            .filter(|d| d.annot.is_some() && d.ap.is_some())
            .map(|d| d.id)
            .collect();
        let mut objects = self.session.regenerate_dimension_writes(&model, &members)?;
        objects.push(self.session.catalog_dimension_write(&model)?);
        self.session.commit(Command {
            kind: CommandKind::SetGroupStandard {
                members: members.len(),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(members.len())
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
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.check_certification()?;
        self.session.check_dimension_sidecar()?;

        // Validate BEFORE touching the model (rule 4: a refusal never leaves
        // a half-written model behind).
        if let Some(t) = style.tolerance {
            t.validate().map_err(|e| EditError::InvalidTolerance {
                reason: e.to_string(),
            })?;
        }
        if let Some(a) = style
            .opacity
            .filter(|a| !crate::dimension::opacity_in_range(*a))
        {
            return Err(EditError::MarkupOpacityOutOfRange { value: a });
        }
        check_line_type_scale(style.line_type_scale)?;
        let mut model = self.session.read_dimension_model();
        let Some(g) = model.group_mut(group) else {
            return Err(EditError::DimensionGroupNotFound { id: group.0 });
        };
        g.style = style;

        let members: Vec<DimensionId> = model
            .members(group)
            .filter(|d| d.annot.is_some() && d.ap.is_some())
            .map(|d| d.id)
            .collect();
        let mut objects = self.session.regenerate_dimension_writes(&model, &members)?;
        objects.push(self.session.catalog_dimension_write(&model)?);
        self.session.commit(Command {
            kind: CommandKind::SetGroupStyle {
                members: members.len(),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(members.len())
    }
}

fn delete_dimension_group_with(
    this: &mut EditSession,
    group: crate::dimension::GroupId,
    policy: GroupDeletion,
) -> Result<usize, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;
    this.check_dimension_sidecar()?;
    // The default group is undeletable, refused BEFORE anything is
    // touched (rule 4). See `EditError::DimensionGroupIsDefault` for what
    // deleting it costs -- the sidecar it produces is well-formed and the
    // READER rejects it as incoherent, so the whole measurement model is
    // gone on the next open, silently.
    //
    // Checked here rather than inside `DimensionModel::remove_group`, and
    // the distinction is deliberate: `remove_group`'s own docs say it
    // "does not touch its members" and leave member fate to callers, so it
    // is a primitive with no policy. This verb is the policy boundary. The
    // sibling `DimensionModel::delete_group` guards the same rule for the
    // reassign-to-default path it implements -- which is exactly the split
    // that let this through.
    if group == crate::dimension::DEFAULT_GROUP_ID {
        return Err(EditError::DimensionGroupIsDefault { id: group.0 });
    }
    let mut model = this.read_dimension_model();
    if model.group(group).is_none() {
        return Err(EditError::DimensionGroupNotFound { id: group.0 });
    }

    let members: Vec<crate::dimension::DimensionId> = model.members(group).map(|d| d.id).collect();

    // Validate BEFORE mutating anything, so a refusal leaves the model
    // exactly as it was rather than half-applied.
    match policy {
        GroupDeletion::Refuse if !members.is_empty() => {
            return Err(EditError::DimensionGroupNotEmpty {
                id: group.0,
                members: members.len(),
            });
        }
        GroupDeletion::Reassign(dest) => {
            if dest == group {
                return Err(EditError::DimensionGroupSelfReassign { id: group.0 });
            }
            if model.group(dest).is_none() {
                return Err(EditError::DimensionGroupNotFound { id: dest.0 });
            }
        }
        GroupDeletion::Refuse => {}
    }

    let mut objects = Vec::new();
    let moved = members.len();

    match policy {
        GroupDeletion::Reassign(dest) => {
            for id in &members {
                if let Some(d) = model.dimension_mut(*id) {
                    d.group = dest;
                }
            }
            // Re-measured against the destination's scale and format --
            // the same shared regenerate path `set_group_scale` uses
            // (R92), never a second one.
            let wired: Vec<crate::dimension::DimensionId> = members
                .iter()
                .copied()
                .filter(|id| {
                    model
                        .dimension(*id)
                        .is_some_and(|d| d.annot.is_some() && d.ap.is_some())
                })
                .collect();
            objects = this.regenerate_dimension_writes(&model, &wired)?;
        }
        GroupDeletion::Refuse => {}
    }

    model.remove_group(group);
    let catalog_write = this.catalog_dimension_write(&model)?;
    objects.push(catalog_write);
    this.commit(Command {
        kind: CommandKind::DeleteDimensionGroup { members: moved },
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(moved)
}
