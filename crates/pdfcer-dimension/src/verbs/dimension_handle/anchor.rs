//! Associative anchors on the edit session (pdfcer-gui request G332): bind a
//! ce dimension's measured point to another ce dimension's centre geometry,
//! and re-solve dependents whenever a target's geometry changes. The model
//! and solver are [`crate::anchor`].

use super::*;

impl<'a, H: DimensionHost> Dimensions<'a, H> {
    /// Each anchor of `dimension` as `(point, anchor, state)`, solved
    /// against the document as it stands; empty for an unknown id.
    #[must_use]
    pub fn dimension_anchors(self, dimension: DimensionId) -> Vec<(usize, Anchor, AnchorState)> {
        crate::verbs::dimension_anchors(self.session.core(), dimension)
    }

    /// Every ce dimension with a point anchored to `target`.
    #[must_use]
    pub fn anchor_dependents(self, target: DimensionId) -> Vec<DimensionId> {
        crate::verbs::read_model(self.session.core()).anchor_dependents(target)
    }

    /// The ce dimensions the last command re-solved through their anchors
    /// (a target moved, rotated, had a vertex edited or its centre mark
    /// changed; a paste carried target and dependent together) or detached
    /// (a target was deleted; a paste carried a dependent without its
    /// target). Cleared by every commit, undo and redo, so it
    /// always describes the newest command only. Shells show it off-canvas:
    /// these are values that changed on ce dimensions the operator did not
    /// select.
    #[must_use]
    pub fn last_anchor_resolutions(self) -> &'a [Resolved] {
        self.session.anchor_report()
    }
}

impl<H: DimensionHost> DimensionsMut<'_, H> {
    /// Anchor measured point `point` of `dimension` to `anchor`, or clear its
    /// anchor with `None`, and solve it at once. ONE undoable command.
    ///
    /// The point moves onto the target and from then on follows it: a
    /// move, rotate or vertex edit of the target re-solves every ce
    /// dimension anchored to it in the same undo entry, and
    /// [`Dimensions::last_anchor_resolutions`] lists them with their before and
    /// after labels. Anchorable points are
    /// [`DimensionKind::anchor_point_count`]; a perimeter vertex or angular
    /// apex anchors too. Clearing leaves the point where it was.
    ///
    /// An anchor that cannot be solved (a nearest rim point with the other
    /// end on the centre) is still stored, the point keeps its position, and
    /// the outcome's state says why.
    ///
    /// # Errors
    ///
    /// `EditError::DimensionNotFound` for an unknown ce dimension or
    /// target; `EditError::AnchorPointOutOfRange`;
    /// `EditError::AnchorRoleNotOnTarget`;
    /// `EditError::AnchorConditionNeedsLinear` for a nearest or farthest
    /// rim point on a non-linear ce dimension; `EditError::AnchorCycle`;
    /// `EditError::AnchorAcrossPages`; plus the locked, encryption,
    /// enforced-certification and newer-sidecar guards. Every refusal
    /// happens before anything changes.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// # use pdfcer_core::dimension::{Anchor, AnchorRole, DimensionId};
    /// # use pdfcer_core::edit::EditSession;
    /// # fn demo(session: &mut EditSession) -> Result<(), pdfcer_core::edit::EditError> {
    /// // Point 0 of ce dimension 3 follows the centre of mark 1.
    /// let anchor = Anchor::new(DimensionId(1), AnchorRole::MarkCentre);
    /// let outcome = session.dimensions_mut().set_dimension_anchor(DimensionId(3), 0, Some(anchor))?;
    /// println!("{} -> {}", outcome.before_label, outcome.after_label);
    /// # Ok(()) }
    /// ```
    pub fn set_dimension_anchor(
        &mut self,
        dimension: DimensionId,
        point: usize,
        anchor: Option<Anchor>,
    ) -> Result<AnchorOutcome, H::Error> {
        Ok(crate::verbs::set_dimension_anchor(
            self.session,
            dimension,
            point,
            anchor,
        )?)
    }

    /// [`DimensionsMut::add_dimension`] with `anchors` bound and solved before the
    /// first bake, as ONE undoable command, so a shell that placed the ce
    /// dimension on snapped centre geometry gets it associative in one step.
    /// `kind`'s anchored points are replaced by their solved positions.
    ///
    /// # Errors
    ///
    /// Everything [`DimensionsMut::add_dimension`] and
    /// [`DimensionsMut::set_dimension_anchor`] refuse, before anything is written.
    pub fn add_dimension_anchored(
        &mut self,
        page_index: usize,
        group: GroupId,
        kind: DimensionKind,
        anchors: &[(usize, Anchor)],
    ) -> Result<(ObjId, DimensionId), H::Error> {
        let fold = |session: &mut H| {
            let _ = pdfcer_session::fold::coalesce(session, 2, CommandKind::AddDimension);
        };
        Ok(crate::verbs::add_dimension_anchored(
            self.session,
            page_index,
            group,
            kind,
            anchors,
            fold,
        )?)
    }
}
