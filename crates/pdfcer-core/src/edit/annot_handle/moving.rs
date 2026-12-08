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
        move_annotation(self.session, annot_id, dx, dy)
    }
}

fn move_annotation(
    this: &mut EditSession,
    annot_id: ObjId,
    dx: f64,
    dy: f64,
) -> Result<AnnotationMove, EditError> {
    // LOCATE first, so "that is not an annotation" is reported as such
    // rather than masked by a certification refusal the caller would then
    // chase on the wrong object — the ordering `delete_annotation`
    // established and for the same reason.
    let (target, _all) = this.locate_annotation(annot_id)?;
    let subtype = target.subtype_label();
    // §12.5.3 Table 165 bit 8 (Locked) covers position and size.
    if target.flags.locked() {
        return Err(EditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        });
    }
    // Encryption first: a document-level refusal outranks the subtype
    // routing below, which would name a verb that fails the same way.
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    // Route the two that already have richer verbs. Refused, not
    // delegated: `move_dimension` re-measures and `move_widget` reports
    // its siblings, and silently doing less under this name would be a
    // second, worse way to move them.
    if let Some(route) = this.delegated_route_for(annot_id, &target) {
        let (verb, why) = match route {
            AnnotationDeletionRoute::Dimension => (
                "move_dimension",
                "a ce dimension must RE-MEASURE when it moves, which this verb does not do",
            ),
            AnnotationDeletionRoute::RedactionMark => ("", ""),
            AnnotationDeletionRoute::General => ("", ""),
        };
        if !verb.is_empty() {
            return Err(EditError::AnnotationMoveWrongVerb {
                subtype: "ce dimension".to_owned(),
                use_instead: verb,
                why,
            });
        }
    }
    if target.subtype == b"Widget" {
        return Err(EditError::AnnotationMoveWrongVerb {
            subtype: "form widget".to_owned(),
            use_instead: "move_widget(fqn, index, dx, dy)",
            why: "a widget belongs to a field, and moving it by object id would leave the field's other widgets unreported",
        });
    }

    this.check_certification()?;

    let Some(rect) = target.rect else {
        return Err(EditError::AnnotationRectMissing { subtype });
    };
    let Some(Object::Dict(dict)) = this.value(annot_id) else {
        return Err(EditError::NotADictionary {
            id: annot_id,
            key: "Rect",
        });
    };
    let mut updated = dict.clone();

    let moved =
        page_tree::Rect::from_corners(rect.llx + dx, rect.lly + dy, rect.urx + dx, rect.ury + dy);
    updated.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(moved.llx),
            Object::Real(moved.lly),
            Object::Real(moved.urx),
            Object::Real(moved.ury),
        ]),
    );

    let graph = this.graph();
    let moved_keys = translated_geometry(&updated, &|o| graph.resolve(o).clone(), dx, dy);
    let mut geometry_keys_moved: Vec<String> = Vec::new();
    for (key, value) in moved_keys {
        updated.insert(Name::from(key), value);
        geometry_keys_moved.push(String::from_utf8_lossy(key).into_owned());
    }

    let appearance_carried = updated.contains_key(b"AP");
    let rect_differences_untouched = updated.contains_key(b"RD");
    let popup_left_behind = updated.get(b"Popup").and_then(Object::as_reference);

    this.commit(Command {
        kind: CommandKind::MoveAnnotation,
        objects: vec![ObjectWrite {
            id: annot_id,
            before: this.core.state.get(&annot_id).cloned(),
            after: Some(Object::Dict(updated)),
        }],
        removals: Vec::new(),
        trailer: None,
    });

    Ok(AnnotationMove {
        subtype,
        from: rect,
        to: moved,
        geometry_keys_moved,
        appearance_carried,
        rect_differences_untouched,
        popup_left_behind,
    })
}
