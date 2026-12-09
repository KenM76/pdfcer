//! Creating, placing and deleting ce dimensions and groups on [`DimensionsMut`].

use super::DimensionsMut;
use crate::edit::*;

impl DimensionsMut<'_> {
    /// Author a dimension onto a page: a `/Line` `/IT /LineDimension`
    /// annotation with a baked `/AP` (leader + value label), placed on its
    /// group's optional-content layer (`/OC` → the group `/OCG`, allocated on
    /// first use and registered in `/OCProperties`), its scale mirrored into
    /// a portable `/Measure` dict, and the authoritative `/PieceInfo` sidecar
    /// updated — ALL additive, ALL one undo entry (decision 011 §2.4).
    ///
    /// Returns the created annotation's [`ObjId`] and the model's
    /// [`DimensionId`]. If `group` is unknown, the dimension joins the
    /// always-present default group (ui-spec §5.3).
    ///
    /// # Errors
    ///
    /// The same guards as [`EditSession::add_markup`]: encryption,
    /// enforced certification, page range, and hidden-object exposure.
    pub fn add_dimension(
        &mut self,
        page_index: usize,
        group: GroupId,
        kind: DimensionKind,
    ) -> Result<(ObjId, DimensionId), EditError> {
        Ok(pdfcer_dimension::verbs::add_dimension(
            self.session,
            page_index,
            group,
            kind,
        )?)
    }

    /// Create a new named dimension group with `unit`'s default number
    /// format (Pass 12.M2). The group starts scale-never-set and visible;
    /// its OCG is allocated lazily on the first dimension. Returns the new
    /// [`GroupId`]. One undo entry.
    ///
    /// # Errors
    ///
    /// Encryption / enforced-certification guards, as the other dimension
    /// operations.
    pub fn add_dimension_group(&mut self, name: &str, unit: Unit) -> Result<GroupId, EditError> {
        self.add_dimension_group_with_format(name, unit.default_format())
    }

    /// **Place a ce dimension** — set where its line stands off and where its
    /// number sits along that line — as one undoable command (Pass 27.1).
    ///
    /// # This, not `move_dimension`, is what dragging a dimension does
    ///
    /// The operator asked for SolidWorks behaviour, and SolidWorks stores a
    /// dimension's placement as a POINT (its API takes one:
    /// `AddDimension2(x, y, z)`, "the text-placement point"). Dragging a
    /// dimension there never moves what it measures — the attachment points
    /// stay on the geometry and the extension lines stretch. Only where the
    /// dimension is DRAWN changes.
    ///
    /// So this writes two fields the value function does not read, which makes
    /// it **value-preserving by construction** rather than by care: no
    /// placement, however far it is dragged, can change the number. That is a
    /// stronger guarantee than [`crate::edit::DimensionsMut::move_dimension`] offers — that one
    /// translates the measured points too, and while a rigid motion preserves
    /// the distance, it does take the dimension off the feature it was
    /// measuring.
    ///
    /// Both are kept. Placement is the drag; translation is for moving a
    /// dimension bodily with the thing it annotates.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`]; [`EditError::AnnotationLocked`]
    /// when its annotation is locked (Table 165 bit 8); plus the encryption
    /// and enforced-certification guards.
    ///
    /// # What the two arguments mean per kind (`Pass 68.0`)
    ///
    /// | kind | `offset` | `text_along` |
    /// |---|---|---|
    /// | [`DimensionKind::Linear`] | standoff perpendicular to the axis, points | position along the dimension line from its midpoint, points |
    /// | [`DimensionKind::Angular`] | **arc radius** from the apex, points, clamped to [`MIN_DIMENSION_ARC_RADIUS`] | position along the arc from its midpoint, **degrees** |
    /// | [`DimensionKind::Circular`] | text distance past the rim, points; negative is inside, clamped at the centre (radius) or the opposite rim (diameter); non-finite resets it to the default | **leader angle**, degrees counter-clockwise from page +x, normalised to `[0, 360)`; non-finite keeps the current angle |
    pub fn place_dimension(
        &mut self,
        dimension: DimensionId,
        offset: f64,
        text_along: f64,
    ) -> Result<(), EditError> {
        Ok(pdfcer_dimension::verbs::place_dimension(
            self.session,
            dimension,
            offset,
            text_along,
        )?)
    }

    /// **Delete a ce dimension**, as one undoable command (Pass 25.6).
    ///
    /// Removes three things together, because leaving any one of them is a
    /// different kind of wrong:
    ///
    /// 1. the reference from its page's `/Annots` — otherwise the page points
    ///    at an object that is gone;
    /// 2. the annotation dictionary and its `/AP` `/N` appearance stream —
    ///    the stream is authored for this dimension alone and referenced by
    ///    nothing else, so leaving it orphans a stream in every later save;
    /// 3. the record from the `/PieceInfo` sidecar — otherwise pdfcer keeps
    ///    believing in a dimension the file no longer contains, and the next
    ///    group-wide re-format would try to regenerate it.
    ///
    /// The group is left alone even when this was its last member. A group is
    /// a named container with a scale the operator calibrated; deleting it as
    /// a side effect of removing the last dimension would throw that
    /// calibration away silently, and re-measuring is not free.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`] for an unknown id or one never wired
    /// into a document, plus the encryption and enforced-certification guards.
    /// Every refusal happens before any mutation (rule 4).
    pub fn delete_dimension(&mut self, dimension: DimensionId) -> Result<(), EditError> {
        self.session.anchor_report =
            pdfcer_dimension::verbs::delete_dimension(self.session, dimension)?;
        Ok(())
    }
}
