//! Transforming page objects, and previewing a transform.

use super::{Objects, ObjectsMut};
use crate::edit::*;

impl<'a> Objects<'a> {
    /// Ask what [`ObjectsMut::transform_objects`] **would** do, without doing it
    /// (`Pass 113.1`).
    ///
    /// `&self`, side-effect-free: it decomposes the session's current page,
    /// runs the identical planner, and throws the planned bytes away. Calling
    /// it a hundred times changes nothing.
    ///
    /// # The preview is the predicate
    ///
    /// **It shares ONE body with the verb**, in the shape
    /// [`crate::edit::Dimensions::vertex_edit_preview`] established, so `preview(..).is_ok()`
    /// **is** the predicate rather than a second implementation that agrees
    /// with it until somebody changes one. A preview that says yes and a call
    /// that then refuses is not a reachable state.
    ///
    /// # Errors
    ///
    /// Exactly what [`ObjectsMut::transform_objects`] would raise for the same
    /// arguments.
    pub fn transform_preview(
        self,
        page_index: usize,
        object_indices: &[usize],
        matrix: crate::vector::Matrix,
        options: crate::vector::TransformOptions,
    ) -> Result<TransformOutcome, EditError> {
        let this = self.session;
        let mut changed = Vec::new();
        let planned = this.vector_plan_only(page_index, |stream, model| {
            let objs = EditSession::resolve_objects(model, object_indices)?;
            let refs: Vec<&crate::vector::VectorObject> = objs.to_vec();
            let (plan, not_kept) =
                crate::vector::edit::plan_transform_many_reporting(stream, &refs, matrix, options)?;
            changed = not_kept;
            Ok(plan)
        })?;
        Ok(TransformOutcome::from_plan(
            planned,
            &changed,
            object_indices,
        ))
    }
}

impl ObjectsMut<'_> {
    /// **Transform several objects at once** — scale, rotate, shear or move a
    /// whole selection by one page-space matrix, as ONE undoable command
    /// (`Pass 113.0`).
    ///
    /// # The verb the consuming shell was blocked on, and why `move_objects`
    /// could not become it
    ///
    /// `move_objects` rewrites numeric **operands**, which can express
    /// translation and nothing else — a rotated rectangle has no `re`
    /// spelling, `line_width` is a user-space scalar a coordinate scale leaves
    /// behind, and an image has no coordinate operand at all (which is why
    /// that verb refuses it with `NotAPath`; text it translates through
    /// `Tm`/`Td`, which cannot rotate or scale). This
    /// wraps each object's operator run in `q <cm> … Q` instead, which never
    /// looks at an operand and is therefore **kind-agnostic by construction**:
    /// a path, a text object, an image XObject, a form XObject and an inline
    /// image are all just a byte span with a CTM. See
    /// [`crate::vector::plan_transform_many`] for the full argument and for
    /// why the emitted matrix is not the one passed in.
    ///
    /// # `matrix` is in PAGE space
    ///
    /// Because that is the space the operator gestures in.
    /// [`Matrix::about`](crate::vector::Matrix::about) composes a scale or
    /// rotation around the pivot a resize grip or rotation handle actually
    /// turns on — the pivot is the **shell's** to choose, by its own request,
    /// so this verb does not invent one.
    ///
    /// # Two named refusals, because they drive different UI
    ///
    /// The requesting shell asked for these to be distinguishable, in as many
    /// words, because *"the two produce different UI"*:
    ///
    /// - [`VectorEditError::DegenerateCtm`](crate::vector::VectorEditError::DegenerateCtm)
    ///   — **this object cannot be transformed at all** (its own captured CTM
    ///   is singular, so there is no local matrix to emit). Do not offer a
    ///   handle.
    /// - [`VectorEditError::SingularTransform`](crate::vector::VectorEditError::SingularTransform)
    ///   — **this drag is degenerate** (the requested matrix maps area to
    ///   zero). Offer the handle; refuse on release. A *negative* scale is not
    ///   this — a mirror is perfectly invertible.
    ///
    /// # Defaults, and the options beside them (`R206`)
    ///
    /// Both behaviours ship for both questions and the default is picked from
    /// ordinary-operator expectation, per the operator's own ruling: *"make
    /// things work both ways as options. default it to your best guess as to
    /// what would be normally expected."* A **mixed selection transforms
    /// whole** ([`MixedSelection`](crate::vector::MixedSelection)) and a
    /// **singular matrix is refused by name**
    /// ([`SingularPolicy`](crate::vector::SingularPolicy)). `R168` is
    /// unaffected: if any object in the selection cannot be transformed at
    /// all, the whole call refuses with a stated reason rather than
    /// transforming the part that qualified.
    ///
    /// # Errors
    ///
    /// [`EditError::VectorEdit`] carrying any of the refusals above, plus
    /// `ObjectOutOfRange` for a stale index and `OverlappingObjectSpans` for a
    /// torn model; and the session-level guards this verb shares with every
    /// other content surgery — encryption, an enforced certification, a page
    /// with no `/Contents`.
    pub fn transform_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        matrix: crate::vector::Matrix,
        options: crate::vector::TransformOptions,
    ) -> Result<TransformOutcome, EditError> {
        let this = &mut *self.session;
        let mut changed = Vec::new();
        let planned = this.vector_surgery_planned(
            CommandKind::TransformObjects,
            page_index,
            |stream, model| {
                let objs = EditSession::resolve_objects(model, object_indices)?;
                let refs: Vec<&crate::vector::VectorObject> = objs.to_vec();
                let (plan, not_kept) = crate::vector::edit::plan_transform_many_reporting(
                    stream, &refs, matrix, options,
                )?;
                changed = not_kept;
                Ok(plan)
            },
        )?;
        Ok(TransformOutcome::from_plan(
            planned,
            &changed,
            object_indices,
        ))
    }

    /// Transform **several objects, each by its own page-space matrix**, as
    /// ONE undoable command — Arrange › Circular with *Rotate objects* gives
    /// every object its own translation and rotation.
    ///
    /// `transforms` holds `(object_index, matrix)`; each matrix is in page
    /// space as in [`Self::transform_objects`] (compose a pivot with
    /// [`Matrix::about`](crate::vector::Matrix::about)). Any object kind, by a
    /// `q <cm> … Q` wrap. `options` applies to the whole call. All-or-nothing:
    /// every index is resolved and every object planned before anything is
    /// written, so a refusal leaves the page unchanged. An empty `transforms`
    /// is a no-op command. See [`crate::vector::plan_transform_each`].
    ///
    /// # Errors
    ///
    /// `ObjectOutOfRange`; `DuplicateObjectInMove` (page index) when one
    /// object is named twice; `OverlappingObjectSpans` when one named object
    /// contains another; `DegenerateCtm`, `SingularTransform`,
    /// `ClampNotExpressible`, `HeterogeneousSelection` as
    /// [`Self::transform_objects`]; and the session-level guards every content
    /// surgery shares.
    pub fn transform_objects_each(
        &mut self,
        page_index: usize,
        transforms: &[(usize, crate::vector::Matrix)],
        options: crate::vector::TransformOptions,
    ) -> Result<TransformOutcome, EditError> {
        let this = &mut *self.session;
        let mut changed = Vec::new();
        let planned = this.vector_surgery_planned(
            CommandKind::TransformObjects,
            page_index,
            |stream, model| {
                let resolved = EditSession::resolve_moves(model, transforms.iter().map(|t| t.0))?;
                let plan: Vec<_> = resolved
                    .into_iter()
                    .zip(transforms)
                    .map(|(obj, &(_, m))| (obj, m))
                    .collect();
                let (plan, not_kept) =
                    crate::vector::edit::plan_transform_each_reporting(stream, &plan, options)?;
                changed = not_kept;
                Ok(plan)
            },
        )?;
        let indices: Vec<usize> = transforms.iter().map(|t| t.0).collect();
        Ok(TransformOutcome::from_plan(planned, &changed, &indices))
    }
}
