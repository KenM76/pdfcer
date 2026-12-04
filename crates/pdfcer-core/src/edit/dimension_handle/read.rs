//! Read-only ce dimension queries on [`Dimensions`].

use super::Dimensions;
use crate::edit::*;

impl<'a> Dimensions<'a> {
    /// The dimensioning model: the catalog `/PieceInfo` sidecar's, plus a
    /// record for each angle, radius or diameter form no record names; a fresh model if
    /// neither exists. Overlay-aware — reflects edits made in this session.
    #[must_use]
    pub fn dimension_model(self) -> DimensionModel {
        self.session.read_dimension_model()
    }

    /// The appearance ce dimension `id` would get if its geometry were
    /// `moved` and committed, for a live drag preview. Read-only: nothing is
    /// staged and no undo entry is made, so it takes `&self` and a shared
    /// session can call it while a render holds a clone.
    ///
    /// Baked by the commit's own path: `id`'s resolved style cascade and
    /// text override over `moved`, through
    /// [`crate::dimension::author_dimension_with_label`]. Painting
    /// `appearance.ap_content` therefore draws what `move_dimension` /
    /// `place_dimension` / `rotate_dimension` would write for the same kind.
    ///
    /// `moved` is taken as given; the verbs that commit it apply their own
    /// refusals.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`] for an unknown `id`;
    /// [`EditError::DimensionGroupNotFound`] if its group is missing from
    /// the sidecar.
    pub fn dimension_preview(
        self,
        id: DimensionId,
        moved: &DimensionKind,
    ) -> Result<crate::dimension::DimensionPreview, EditError> {
        let model = self.session.read_dimension_model();
        let record = model
            .dimension(id)
            .ok_or(EditError::DimensionNotFound { id: id.0 })?;
        let group = model
            .group(record.group)
            .ok_or(EditError::DimensionGroupNotFound { id: record.group.0 })?;
        let style = crate::dimension::resolve_style(group, &record.style)
            .on_user_unit(self.session.dimension_user_unit(record));
        let appearance = crate::dimension::author_dimension_with_label(
            moved,
            style,
            record.label_override.as_deref(),
        );
        Ok(crate::dimension::DimensionPreview::new(appearance))
    }

    /// The appearance [`crate::edit::DimensionsMut::add_dimension`] would bake for `kind`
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
    /// [`EditError::DimensionGroupNotFound`] for an unknown `group`, as
    /// `add_dimension` refuses it.
    pub fn new_dimension_preview(
        self,
        group: GroupId,
        kind: &DimensionKind,
    ) -> Result<crate::dimension::DimensionPreview, EditError> {
        let model = self.session.read_dimension_model();
        let group = model
            .group(group)
            .ok_or(EditError::DimensionGroupNotFound { id: group.0 })?;
        let appearance = author_dimension(kind, DimensionStyle::from(group));
        Ok(crate::dimension::DimensionPreview::new(appearance))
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
        let Ok(slots) = self.session.page_slots() else {
            return Vec::new();
        };
        let Some(page_id) = slots.get(page_index).map(|s| s.id) else {
            return Vec::new();
        };
        let model = self.session.read_dimension_model();
        model
            .dimensions()
            .iter()
            .filter_map(|record| {
                let annot_id = record.annot?;
                let dict = self.session.value(annot_id)?.as_dict()?;
                // `/P` names the page the annotation lives on (§12.5.2). A
                // dimension authored onto another page must not be clickable
                // here, and comparing ids is the only honest test — the
                // sidecar deliberately does not duplicate the page.
                if dict.get(b"P").and_then(Object::as_reference) != Some(page_id) {
                    return None;
                }
                let rect = dict.get(b"Rect")?.as_array()?;
                let v: Vec<f64> = rect.iter().filter_map(Object::as_number).collect();
                let [llx, lly, urx, ury] = v[..] else {
                    return None;
                };
                // Normalised: §7.9.5 allows either corner order, and a shell
                // that assumed min/max would silently fail to hit a rect
                // written the other way round.
                Some((
                    record.id,
                    [llx.min(urx), lly.min(ury), llx.max(urx), lly.max(ury)],
                ))
            })
            .collect()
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
    /// [`crate::edit::Dimensions::dimension_rects`] already performs, and a shell reconstructing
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
    /// - **Overlay-aware**, exactly like [`crate::edit::Dimensions::dimension_rects`]: a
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
        let Ok(slots) = self.session.page_slots() else {
            return Vec::new();
        };
        let Some(page_id) = slots.get(page_index).map(|s| s.id) else {
            return Vec::new();
        };
        let model = self.session.read_dimension_model();
        // Collected as a set of ids first, then emitted in group order. The
        // other way round — pushing group ids as dimensions are walked and
        // deduping afterwards — would order the result by AUTHORING order of
        // the first member, which reshuffles when a dimension is deleted.
        let mut present: Vec<GroupId> = Vec::new();
        for record in model.dimensions() {
            if present.contains(&record.group) {
                continue;
            }
            let Some(annot_id) = record.annot else {
                continue; // not wired into any page yet
            };
            let Some(dict) = self.session.value(annot_id).and_then(Object::as_dict) else {
                continue;
            };
            // `/P` names the page the annotation lives on (§12.5.2) — the
            // same test `dimension_rects` applies, and the only honest one:
            // the sidecar deliberately does not duplicate the page.
            if dict.get(b"P").and_then(Object::as_reference) != Some(page_id) {
                continue;
            }
            present.push(record.group);
        }
        model
            .groups()
            .iter()
            .map(|g| g.id)
            .filter(|id| present.contains(id))
            .collect()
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
    /// cost paid forever — the same call made when [`EditSession::adopt_preview`]
    /// subsumed the `adopt_refusal` that was asked for.
    ///
    /// # It cannot disagree with the verb
    ///
    /// Preview and mutation share ONE body ([`EditSession::vertex_edit_plan`]),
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
    ) -> Result<VertexOutcome, EditError> {
        self.session
            .vertex_edit_plan(dimension, edit)
            .map(|(o, _)| o)
    }
}
