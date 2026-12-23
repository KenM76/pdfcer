//! Read-only ce dimension queries on [`Dimensions`].

use super::*;

impl<'a, H: DimensionHost> Dimensions<'a, H> {
    /// The dimensioning model: the catalog `/PieceInfo` sidecar's, plus a
    /// record for each angle, radius or diameter form no record names; a fresh model if
    /// neither exists. Overlay-aware — reflects edits made in this session.
    #[must_use]
    pub fn dimension_model(self) -> DimensionModel {
        crate::verbs::read_model(self.session.core())
    }

    /// The appearance ce dimension `id` would get if its geometry were
    /// `moved` and committed, for a live drag preview. Read-only: nothing is
    /// staged and no undo entry is made, so it takes `&self` and a shared
    /// session can call it while a render holds a clone.
    ///
    /// Baked by the commit's own path: `id`'s resolved style cascade and
    /// text override over `moved`, through
    /// [`crate::author_dimension_with_label`]. Painting
    /// `appearance.ap_content` therefore draws what `move_dimension` /
    /// `place_dimension` / `rotate_dimension` would write for the same kind.
    ///
    /// `moved` is taken as given; the verbs that commit it apply their own
    /// refusals.
    ///
    /// # Errors
    ///
    /// `EditError::DimensionNotFound` for an unknown `id`;
    /// `EditError::DimensionGroupNotFound` if its group is missing from
    /// the sidecar.
    pub fn dimension_preview(
        self,
        id: DimensionId,
        moved: &DimensionKind,
    ) -> Result<crate::DimensionPreview, H::Error> {
        Ok(crate::verbs::dimension_preview(
            self.session.core(),
            id,
            moved,
        )?)
    }

    /// The appearance [`DimensionsMut::add_dimension`] would bake for `kind`
    /// in `group`, for a placing preview of a ce dimension that has no id
    /// yet. Read-only: nothing is staged and no undo entry is made.
    ///
    /// The style is `group`'s, derived exactly as `add_dimension` derives
    /// it (a new ce dimension has no overrides and no text override), so
    /// painting `appearance.ap_content` draws the bytes the placing click
    /// writes. The page does not enter the appearance.
    ///
    /// # Errors
    ///
    /// `EditError::DimensionGroupNotFound` for an unknown `group`, as
    /// `add_dimension` refuses it.
    pub fn new_dimension_preview(
        self,
        group: GroupId,
        kind: &DimensionKind,
    ) -> Result<crate::DimensionPreview, H::Error> {
        Ok(crate::verbs::new_dimension_preview(
            self.session.core(),
            group,
            kind,
        )?)
    }

    /// Every ce dimension wired onto `page_index`, with its page-space
    /// `/Rect` as `[llx, lly, urx, ury]` — the query a shell hit-tests
    /// against to let an operator click one (Pass 25.5).
    ///
    /// # Why this lives in the core rather than in the shell
    ///
    /// "Which ce dimensions are on this page, and where" needs the sidecar
    /// model, the annotation objects, and the session overlay resolved
    /// together. A GUI that assembled that itself would be reaching through
    /// three layers to rebuild something the session already knows, and would
    /// go stale the first time any of the three changed shape. It is also the
    /// query a CLI needs to report what is on a page, so it belongs where both
    /// shells can reach it (`ARCHITECTURE.md` §3).
    ///
    /// Returned in sidecar order, which is authoring order. Dimensions not yet
    /// wired into a document, or whose annotation has no readable `/Rect`, are
    /// omitted — there is nothing on the page to click.
    ///
    /// **Overlay-aware**: a dimension moved this session reports its NEW rect,
    /// so a shell hit-tests what the operator can currently see rather than
    /// what the file said on open (decision 018's discipline, applied to
    /// annotations).
    #[must_use]
    pub fn dimension_rects(self, page_index: usize) -> Vec<(DimensionId, [f64; 4])> {
        crate::verbs::dimension_rects(self.session.core(), page_index)
    }

    /// Every distinct ce dimension **group** with at least one dimension on
    /// `page_index`, in the model's own group order (Pass 52.2).
    ///
    /// # Why this exists, and why it is not a shell-side filter
    ///
    /// [`DimensionModel`] is **document-global**: a `DimensionRecord` names
    /// its group and its annotation, and nothing else. Page ownership is not
    /// in the sidecar at all — it is carried by the annotation's `/P` entry
    /// (§12.5.2), which means answering *"which groups are on this page"*
    /// needs the sidecar, the annotation objects and the session overlay
    /// resolved together. That is precisely the assembly
    /// [`Dimensions::dimension_rects`] already performs, and a shell reconstructing
    /// it would be reaching through three layers to rebuild something the
    /// session knows (project rule 2, `ARCHITECTURE.md` §3).
    ///
    /// # What it is FOR
    ///
    /// [`suggest_scale`](crate::export::dxf::suggest_scale) reads the whole
    /// model, so a DXF export driven by it is document-wide. On a sheet set
    /// that is wrong in two directions: an unambiguous page-1 export can be
    /// refused because page 3 holds a 1:5 detail, and — the dangerous half —
    /// a page 1 with no calibration of its own can be exported at page 3's
    /// scale without anything looking odd. Feeding this list to
    /// [`suggest_scale_for_groups`](crate::export::dxf::suggest_scale_for_groups)
    /// scopes the inference to the pages actually being written.
    ///
    /// # Contract
    ///
    /// - **Deduplicated**, and in [`DimensionModel::groups`] order rather
    ///   than in dimension order, so the result is stable across calls and a
    ///   caller can pair it against the group list it already displays.
    /// - **Overlay-aware**, exactly like [`Dimensions::dimension_rects`]: a
    ///   dimension authored or moved this session counts, because the
    ///   annotation is read through the session rather than from the base
    ///   revision.
    /// - Dimensions **not yet wired into a document** (`annot` is `None`) are
    ///   omitted — they belong to no page yet, and guessing one would be the
    ///   invention this accessor exists to avoid.
    /// - An out-of-range `page_index`, or a page tree that will not walk,
    ///   yields an empty list rather than an error. Every caller's next move
    ///   on "no groups" is the same as on "cannot tell": treat the page as
    ///   uncalibrated and say so.
    #[must_use]
    pub fn dimension_groups_on_page(self, page_index: usize) -> Vec<GroupId> {
        crate::verbs::dimension_groups_on_page(self.session.core(), page_index)
    }

    /// What a vertex edit WOULD do, evaluated without mutating anything
    /// (`Pass 107.0`) — the preflight the three verbs above owe their callers.
    ///
    /// # It is also the refusal predicate
    ///
    /// `vertex_edit_preview(id, edit).err()` is `Option<EditError>`: exactly
    /// the narrower `*_refusal` shape a shell needs in order to grey a menu
    /// item, with the resulting label and vertex count in it as well.
    /// Shipping both would be two entry points for one question, which is a
    /// cost paid forever — the same call made when `EditSession::adopt_preview`
    /// subsumed the `adopt_refusal` that was asked for.
    ///
    /// # It cannot disagree with the verb
    ///
    /// Preview and mutation share ONE body in `pdfcer_dimension`,
    /// `&self` and side-effect-free. The alternative — a second
    /// implementation of the same guards — is two things that must agree and
    /// eventually will not, and the way that fails is a greyed-out control for
    /// an operation that would have worked, or a live one for an operation
    /// that refuses.
    ///
    /// # Errors
    ///
    /// Exactly the corresponding verb's, evaluated identically.
    pub fn vertex_edit_preview(
        self,
        dimension: DimensionId,
        edit: VertexEdit,
    ) -> Result<VertexOutcome, H::Error> {
        Ok(crate::verbs::vertex_edit_preview(
            self.session.core(),
            dimension,
            edit,
        )?)
    }
}

impl<'a, H: DimensionHost> Dimensions<'a, H> {
    /// The ce dimension annotation `annot` draws, if it draws one.
    #[must_use]
    pub fn dimension_for_annotation(self, annot: ObjId) -> Option<DimensionId> {
        crate::verbs::dimension_for_annotation(self.session.core(), annot)
    }
}
