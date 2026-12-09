//! Moving, copying and cutting annotations.

use crate::edit::*;

impl<'a> Annotations<'a> {
    /// **Copy a selection of ANNOTATIONS to a clipboard payload**
    /// (`Pass 120.4`).
    ///
    /// `annotation_indices` index the page's `/Annots` in document order —
    /// the same order [`crate::annot::page_annotations`] returns and a shell
    /// enumerates with. **A different address space from
    /// [`EditSession::copy_objects`]'**: an annotation is not content, so it has no
    /// paint-order index, which is why the two verbs cannot share one list.
    ///
    /// # Errors
    ///
    /// [`EditError::PageOutOfRange`], or [`EditError::VectorEdit`] with
    /// `ObjectOutOfRange` for an annotation index the page does not have —
    /// refusing the whole call, not the valid remainder (`R168`).
    pub fn copy_annotations(
        self,
        page_index: usize,
        annotation_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.session
            .objects()
            .copy_selection(page_index, &[], annotation_indices)
    }
}

impl AnnotationsMut<'_> {
    /// **Cut annotations** — copy them to the clipboard and remove them, as
    /// ONE undo entry (`Pass 168.0`).
    ///
    /// The annotation twin of [`EditSession::cut_objects`], which had covered
    /// content objects only since `Pass 120.x`: a marked-up drawing's marquee
    /// catches comments and ce dimensions, and until now the only thing that
    /// could be *cut* out of one was the geometry underneath them.
    ///
    /// `annotation_indices` are positions in the page's `/Annots` array —
    /// the same address space [`Annotations::copy_annotations`] takes, and
    /// deliberately not the content objects' paint-order space.
    ///
    /// # Errors
    ///
    /// Everything [`Annotations::copy_annotations`] or [`Self::delete_annotation`]
    /// would raise, plus [`EditError::CutWouldNotSurvive`] — see
    /// [`EditSession::cut_selection`], whose body this is.
    pub fn cut_annotations(
        &mut self,
        page_index: usize,
        annotation_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.session
            .objects_mut()
            .cut_selection(page_index, &[], annotation_indices)
    }

    /// Translate an annotation by `(dx, dy)` in default user space
    /// (`Pass 149.0`) — the move verb that markup, links, redaction marks and
    /// stamps did not have.
    ///
    /// # Why a `/Rect` translation is the whole mechanism, and is not a shortcut
    ///
    /// pdfcer authors every appearance with `/Matrix` identity, `BBox` equal to
    /// the annotation's `/Rect`, and the artwork drawn in **absolute page
    /// coordinates** (see `annot_author`'s "Placement discipline"). §12.5.5
    /// then computes matrix **A** by mapping the `Matrix`-transformed `BBox`
    /// onto `/Rect`. Move `/Rect` by `(dx, dy)` and **A** becomes a pure
    /// translation by exactly `(dx, dy)`:
    ///
    /// - the painted artwork moves with it, 1:1;
    /// - no aspect ratio changes, so §12.5.5's anisotropic-stretch trap is
    ///   not merely avoided but unreachable;
    /// - the appearance stream is **not rewritten**, so an `/AP` pdfcer did
    ///   not author survives a move intact.
    ///
    /// That last point is why this verb does not regenerate: rebuilding the
    /// appearance from pdfcer's own model would silently replace a foreign
    /// tool's artwork with pdfcer's rendering of the same annotation. A move
    /// is not a restyle.
    ///
    /// # What it therefore MUST also do, and what the row said was hard
    ///
    /// The painted result would be right and the **document** would be wrong.
    /// An annotation's geometry keys — `/L`, `/Vertices`, `/InkList`,
    /// `/QuadPoints`, `/CL` — hold absolute page coordinates too, and any
    /// tool that regenerates an appearance reads *those*, not the `/AP`. Move
    /// `/Rect` alone and the annotation renders in the new place until
    /// somebody else's viewer regenerates it back into the old one.
    ///
    /// So every geometry key present is translated by the same vector, and
    /// [`AnnotationMove::geometry_keys_moved`] names which were found.
    ///
    /// # Two things deliberately NOT translated, both disclosed
    ///
    /// - **`/RD`** — rect *differences* are four inset distances, not
    ///   coordinates. Translating them would deform the annotation while
    ///   claiming to have moved it.
    /// - **`/Popup`** — a separate annotation with its own placement, which
    ///   §12.5.6.14 leaves to the reader. Reported so a shell can choose to
    ///   move it too.
    ///
    /// # Routing
    ///
    /// A ce dimension and a form widget already have move verbs with more to
    /// do than this one — a ce dimension must re-measure, a widget belongs to
    /// a field. Both are **refused by name** here rather than half-handled,
    /// so there is never a second way to move them that does less.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`], the certification gate, a target
    /// that is not an annotation, an annotation with no `/Rect` to move, and
    /// the two routing refusals above.
    pub fn move_annotation(
        &mut self,
        annot_id: ObjId,
        dx: f64,
        dy: f64,
    ) -> Result<AnnotationMove, EditError> {
        pdfcer_annot::verbs::move_annotation(self.session, annot_id, dx, dy, super::is_ce_dimension)
            .map_err(EditError::from)
    }
}
