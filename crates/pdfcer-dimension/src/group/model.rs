//! The authoritative dimension model: records and their groups.

use super::*;

/// One dimension in the model: its immutable geometry, its group, and its
/// in-document wiring handles (the annotation + appearance object numbers,
/// filled in once saved — so a scale change can find and regenerate each
/// member's baked `/AP`).
///
/// **Not `Copy` since `Pass 107.0`**, for the one reason
/// [`DimensionKind`]'s own note gives: it contains a [`DimensionKind`], and a
/// perimeter's vertex list is not bit-copyable.
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionRecord {
    /// Stable identifier.
    pub id: DimensionId,
    /// The group this dimension belongs to.
    pub group: GroupId,
    /// The immutable geometry.
    pub kind: DimensionKind,
    /// The authored annotation object (`None` until wired into a document).
    pub annot: Option<ObjId>,
    /// The authored `/AP` `/N` appearance-stream object (`None` until wired).
    pub ap: Option<ObjId>,
    /// **This ce dimension's own style overrides** (`Pass 69.0`) — the bottom
    /// tier of the cascade ([`crate::style`]). `Default::default()` (every
    /// field `None`) means "inherit everything from the group", which is what
    /// every ce dimension authored before this Pass carries.
    ///
    /// On [`DimensionRecord`] rather than on [`DimensionKind`], deliberately
    /// and for the same reason the ui-spec gives for tolerance: `DimensionKind`
    /// is documented in-source as *the immutable geometry*, and a style is
    /// presentation layered on top of a measurement — exactly parallel to how
    /// [`Group`] layers a [`NumberFormat`] over `measured_points`.
    pub style: crate::style::StyleOverrides,
    /// **The operator's text override** (`Pass 175.0`, decision 097) — the
    /// caption this ce dimension PRINTS while the override is in force, or
    /// `None` when it prints its measurement.
    ///
    /// # This SHADOWS the measurement; it never replaces it
    ///
    /// Decision 097 is explicit and the distinction is the whole point of the
    /// feature: [`Self::kind`] keeps the measured geometry untouched, the
    /// group keeps its scale and format, and clearing this field back to
    /// `None` restores the measured caption **exactly, with no
    /// re-measurement**. The operator asked for precisely that property —
    /// *"an option if it can be selected to be overridden or not so the
    /// override can be undone"* — which is a requirement about the
    /// reversibility of the OVERRIDE, not about the undo stack (an override
    /// that were merely undoable would be reversible only until the next
    /// edit, like every other command).
    ///
    /// # Why it lives on the record and not in `StyleOverrides`
    ///
    /// `StyleOverrides` is a CASCADE tier: every field there means "this ce
    /// dimension's answer, or inherit the group's". A text override has no
    /// group tier and must never acquire one — a group-wide "all these
    /// dimensions read 55 5/8" is not a thing any drafting standard has, and
    /// modelling it as inheritable would make one operator keystroke silently
    /// re-caption a whole drawing. It is a per-ce-dimension fact or it is
    /// nothing.
    ///
    /// # `<DIM>` is substituted, so the measurement can stay visible
    ///
    /// The stored string may contain the token `<DIM>`, which
    /// [`crate::author_dimension_with_label`] replaces with the measured
    /// caption (prefix + value + tolerance). `2X <DIM> TYP` therefore keeps
    /// tracking the geometry while carrying the operator's annotation — see
    /// that function for the full contract and for why a bare override
    /// replaces the caption WHOLE.
    ///
    /// # Round-trip
    ///
    /// Persisted as the sidecar's `/LabelOverride` key (see
    /// [`crate::sidecar`]), so the override survives save-and-reopen — which
    /// decision 097 requires by name, because an override that lived only in
    /// session state would silently revert on the next open and the operator
    /// would have no way to tell an expired override from one that never took.
    pub label_override: Option<String>,
    /// Measured points bound to another ce dimension's centre geometry, as
    /// `(point index, anchor)` sorted by index; see [`crate::anchor`]. The
    /// points in [`Self::kind`] are the last solved positions.
    pub anchors: Vec<(usize, crate::anchor::Anchor)>,
}

/// The authoritative dimensioning model — the whole `/PieceInfo` sidecar's
/// logical content (decision 011 §2.4). Groups + dimensions + the id
/// counters. Serialised by [`crate::sidecar`]; never depends on Vec order for
/// identity (uses [`GroupId`]/[`DimensionId`]).
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionModel {
    pub(crate) groups: Vec<Group>,
    pub(crate) dimensions: Vec<DimensionRecord>,
    pub(crate) next_group: u32,
    pub(crate) next_dim: u32,
    /// The stored `/Private` keys this build does not own, written back as
    /// read (see [`crate::ids`]).
    pub(crate) unknown_keys: pdfcer_model::object::Dict,
}

impl Default for DimensionModel {
    fn default() -> Self {
        Self::new()
    }
}

impl DimensionModel {
    /// A fresh model with the single always-present default group (ui-spec
    /// §5.3): "Default", millimetre unit, scale never-set, layer visible.
    #[must_use]
    pub fn new() -> Self {
        let default = Group::new(DEFAULT_GROUP_ID, "Default", Unit::Millimeter);
        Self {
            groups: vec![default],
            dimensions: Vec::new(),
            next_group: 1,
            next_dim: 0,
            unknown_keys: pdfcer_model::object::Dict::new(),
        }
    }

    /// An empty model with **no** groups — the reconstruction seed for the
    /// sidecar deserializer, which then re-inserts every stored group
    /// (including the default) with its exact id and fields. Not a normal
    /// entry point (a live model always has the default group — use
    /// [`Self::new`]).
    #[must_use]
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
    pub fn empty() -> Self {
        Self {
            groups: Vec::new(),
            dimensions: Vec::new(),
            next_group: 0,
            next_dim: 0,
            unknown_keys: pdfcer_model::object::Dict::new(),
        }
    }

    /// Every group, in insertion order (the default group first).
    #[must_use]
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Every dimension, in insertion order.
    #[must_use]
    pub fn dimensions(&self) -> &[DimensionRecord] {
        &self.dimensions
    }

    /// The group with `id`, or `None`.
    #[must_use]
    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// Mutable access to the group with `id`, or `None`.
    pub fn group_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    /// The dimension with `id`, or `None`.
    #[must_use]
    pub fn dimension(&self, id: DimensionId) -> Option<&DimensionRecord> {
        self.dimensions.iter().find(|d| d.id == id)
    }

    /// Mutable access to the dimension with `id`.
    pub fn dimension_mut(&mut self, id: DimensionId) -> Option<&mut DimensionRecord> {
        self.dimensions.iter_mut().find(|d| d.id == id)
    }

    /// Remove the group with `id`, returning whether it existed.
    ///
    /// **Does not touch its members.** Callers decide what happens to them
    /// — see `EditSession::dimensions_mut().delete_dimension_group_with` and `GroupDeletion`,
    /// where that decision is the operator's rather than this model's. A
    /// remover that silently orphaned dimensions would leave records whose
    /// `group` resolves to nothing, and every reader of this model would
    /// then need a "what if the group is missing" branch.
    pub fn remove_group(&mut self, id: GroupId) -> bool {
        let before = self.groups.len();
        self.groups.retain(|g| g.id != id);
        self.groups.len() != before
    }

    /// Set a group's scale state and number format in one step (the
    /// scale-entry / group-panel commit). No-op for an unknown group.
    pub fn set_group_scale(&mut self, id: GroupId, scale: ScaleState, format: NumberFormat) {
        if let Some(g) = self.group_mut(id) {
            g.scale = scale;
            g.format = format;
        }
    }

    /// Toggle (or set) a group's default layer visibility. The default group
    /// is un-hideable (ui-spec §5.3): a request to hide it is ignored.
    /// Returns the resulting visibility.
    pub fn set_group_visible(&mut self, id: GroupId, visible: bool) -> bool {
        if id == DEFAULT_GROUP_ID && !visible {
            return true; // un-hideable
        }
        if let Some(g) = self.group_mut(id) {
            g.visible = visible;
            g.visible
        } else {
            true
        }
    }

    /// The dimensions belonging to `group`, in insertion order.
    pub fn members(&self, group: GroupId) -> impl Iterator<Item = &DimensionRecord> + '_ {
        self.dimensions.iter().filter(move |d| d.group == group)
    }

    /// How many dimensions belong to `group` (the count the group panel shows).
    #[must_use]
    pub fn member_count(&self, group: GroupId) -> usize {
        self.members(group).count()
    }

    /// The displayed value of a dimension under its group's scale + format —
    /// the derived value (decision 011 §2.3). `None` for an unknown dimension.
    #[must_use]
    pub fn display(&self, id: DimensionId) -> Option<MeasurementDisplay> {
        let d = self.dimension(id)?;
        let g = self.group(d.group)?;
        Some(d.kind.display_with(g.scale, g.format))
    }

    /// The text override in force on `id`, or `None` when that ce dimension
    /// prints its measurement (`Pass 175.0`, decision 097).
    ///
    /// # Read this ALONGSIDE [`Self::display`], never instead of it
    ///
    /// [`Self::display`] deliberately keeps answering the MEASURED value even
    /// while an override is in force, because that is the question it has
    /// always answered and a surface that needs the measurement (a re-measure
    /// check, a scale preview, an export of what the drawing actually says it
    /// measured) still needs it. The caption that PRINTS is a different
    /// question, answered by [`crate::author_dimension_with_label`].
    ///
    /// A surface showing a ce dimension to an operator owes BOTH: rule 4 asks
    /// that a caption diverging from its measurement be disclosed, and the
    /// only way to disclose a divergence is to show the two things that
    /// diverge. `pdfcer`'s `dimension-list` prints `override=…` beside the
    /// measured `value=…` for exactly this reason.
    #[must_use]
    pub fn label_override(&self, id: DimensionId) -> Option<&str> {
        self.dimension(id)?.label_override.as_deref()
    }

    /// Delete `group`, reassigning its members to the default group (ui-spec
    /// §5.2: never a silent orphan). The default group cannot be deleted.
    /// Returns how many members were reassigned.
    /// Remove one dimension from the model, returning whether it was there.
    ///
    /// The record only — the caller owns removing the annotation objects it
    /// names. Keeping those two halves in one method would put document
    /// mutation inside the pure model, which is what keeps this type testable
    /// without a `Document` at all.
    ///
    /// The dimension's GROUP is deliberately left, even when this was its last
    /// member: a group is a named container carrying a scale the operator
    /// calibrated, and discarding that as a side effect of removing the last
    /// dimension would silently throw away work that is not cheap to redo.
    pub fn remove_dimension(&mut self, id: DimensionId) -> bool {
        let before = self.dimensions.len();
        self.dimensions.retain(|d| d.id != id);
        self.dimensions.len() != before
    }

    pub fn delete_group(&mut self, id: GroupId) -> usize {
        if id == DEFAULT_GROUP_ID {
            return 0;
        }
        let mut moved = 0;
        for d in &mut self.dimensions {
            if d.group == id {
                d.group = DEFAULT_GROUP_ID;
                moved += 1;
            }
        }
        self.groups.retain(|g| g.id != id);
        moved
    }
}
