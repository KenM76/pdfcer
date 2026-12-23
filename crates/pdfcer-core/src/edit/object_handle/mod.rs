//! The vector-object feature handle: listing, moving, transforming,
//! copying, pasting, deleting, painting, grouping and restacking page
//! objects, reached as `session.objects()` (previews and copies) or
//! `session.objects_mut()` (edits). Path node editing is on `nodes_mut()`.
//! Behaviour is that of the session verbs replaced, whose `#[deprecated]`
//! forwarders go when `pdfcer-gui` reports the migration (decision 234 item 3a).

mod clip;
mod host;

use crate::edit::*;
use crate::vector::{Matrix, ObjectClip, RestackOutcome, StackMove, StrokeStyle, TransformOptions};
use pdfcer_vector::verbs::objects_handle as handle;
use std::ops::{Deref, DerefMut};

impl handle::ObjectsHost for EditSession {
    type Error = EditError;
}

/// Read-only verbs; a `Copy` borrow from [`EditSession::objects`].
pub type Objects<'a> = handle::Objects<'a, EditSession>;

/// Edits, from [`EditSession::objects_mut`]. The handle's verbs live in
/// `pdfcer_vector::verbs::objects_handle`; the paste, grouping, restack and
/// form verbs that need session state are inherent here.
#[derive(Debug)]
pub struct ObjectsMut<'a> {
    pub(in crate::edit) inner: handle::ObjectsMut<'a, EditSession>,
}

impl<'a> Deref for ObjectsMut<'a> {
    type Target = handle::ObjectsMut<'a, EditSession>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for ObjectsMut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl EditSession {
    /// The read-only objects verbs of this session.
    pub const fn objects(&self) -> Objects<'_> {
        Objects::new(self)
    }

    /// The objects edits of this session.
    pub const fn objects_mut(&mut self) -> ObjectsMut<'_> {
        ObjectsMut {
            inner: handle::ObjectsMut::new(self),
        }
    }
}

// Deprecated forwarders: counted by `tools/check-forwarders.py`, not by the
// type-size gate.
impl EditSession {
    /// Forwarder for [`ObjectsMut::move_object`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().move_object`; forwarder: gui"
    )]
    pub fn move_object(
        &mut self,
        page_index: usize,
        object_index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        self.objects_mut()
            .move_object(page_index, object_index, dx, dy)
    }

    /// Forwarder for [`ObjectsMut::delete_object`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().delete_object`; forwarder: gui"
    )]
    pub fn delete_object(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<Vec<String>, EditError> {
        self.objects_mut().delete_object(page_index, object_index)
    }

    /// Forwarder for [`ObjectsMut::move_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().move_objects`; forwarder: gui"
    )]
    pub fn move_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        dx: f64,
        dy: f64,
    ) -> Result<Vec<String>, EditError> {
        self.objects_mut()
            .move_objects(page_index, object_indices, dx, dy)
    }

    /// Forwarder for [`ObjectsMut::move_objects_each`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().move_objects_each`; forwarder: gui"
    )]
    pub fn move_objects_each(
        &mut self,
        page_index: usize,
        moves: &[(usize, f64, f64)],
    ) -> Result<Vec<String>, EditError> {
        self.objects_mut().move_objects_each(page_index, moves)
    }

    /// Forwarder for [`ObjectsMut::transform_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().transform_objects`; forwarder: gui"
    )]
    pub fn transform_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        matrix: crate::vector::Matrix,
        options: crate::vector::TransformOptions,
    ) -> Result<TransformOutcome, EditError> {
        self.objects_mut()
            .transform_objects(page_index, object_indices, matrix, options)
    }

    /// Forwarder for [`ObjectsMut::transform_objects_each`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().transform_objects_each`; forwarder: gui"
    )]
    pub fn transform_objects_each(
        &mut self,
        page_index: usize,
        transforms: &[(usize, crate::vector::Matrix)],
        options: crate::vector::TransformOptions,
    ) -> Result<TransformOutcome, EditError> {
        self.objects_mut()
            .transform_objects_each(page_index, transforms, options)
    }

    /// Forwarder for [`Objects::transform_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects().transform_preview`; forwarder: gui"
    )]
    pub fn transform_preview(
        &self,
        page_index: usize,
        object_indices: &[usize],
        matrix: crate::vector::Matrix,
        options: crate::vector::TransformOptions,
    ) -> Result<TransformOutcome, EditError> {
        self.objects()
            .transform_preview(page_index, object_indices, matrix, options)
    }

    /// Forwarder for [`Objects::copy_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects().copy_objects`; forwarder: gui"
    )]
    pub fn copy_objects(
        &self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.objects().copy_objects(page_index, object_indices)
    }

    /// Forwarder for [`Objects::copy_selection`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects().copy_selection`; forwarder: gui"
    )]
    pub fn copy_selection(
        &self,
        page_index: usize,
        object_indices: &[usize],
        annotation_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.objects()
            .copy_selection(page_index, object_indices, annotation_indices)
    }

    /// Forwarder for [`ObjectsMut::paste_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().paste_objects`; forwarder: gui"
    )]
    pub fn paste_objects(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<PasteOutcome, EditError> {
        self.objects_mut().paste_objects(page_index, clip, at)
    }

    /// Forwarder for [`ObjectsMut::paste_objects_on_layer`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().paste_objects_on_layer`; forwarder: gui"
    )]
    pub fn paste_objects_on_layer(
        &mut self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
        layer: Option<ObjId>,
    ) -> Result<PasteOutcome, EditError> {
        self.objects_mut()
            .paste_objects_on_layer(page_index, clip, at, layer)
    }

    /// Forwarder for [`Objects::paste_preview`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects().paste_preview`; forwarder: gui"
    )]
    pub fn paste_preview(
        &self,
        page_index: usize,
        clip: &crate::vector::ObjectClip,
        at: crate::vector::Matrix,
    ) -> Result<PasteOutcome, EditError> {
        self.objects().paste_preview(page_index, clip, at)
    }

    /// Forwarder for [`ObjectsMut::cut_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().cut_objects`; forwarder: gui"
    )]
    pub fn cut_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.objects_mut().cut_objects(page_index, object_indices)
    }

    /// Forwarder for [`ObjectsMut::cut_selection`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().cut_selection`; forwarder: gui"
    )]
    pub fn cut_selection(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        annotation_indices: &[usize],
    ) -> Result<crate::vector::ObjectClip, EditError> {
        self.objects_mut()
            .cut_selection(page_index, object_indices, annotation_indices)
    }

    /// Forwarder for [`ObjectsMut::set_object_paint`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().set_object_paint`; forwarder: gui"
    )]
    pub fn set_object_paint(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        fill: Option<crate::annot_author::Color>,
        stroke: Option<crate::annot_author::Color>,
    ) -> Result<PaintOutcome, EditError> {
        self.objects_mut()
            .set_object_paint(page_index, object_indices, fill, stroke)
    }

    /// Forwarder for [`ObjectsMut::delete_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().delete_objects`; forwarder: gui"
    )]
    pub fn delete_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<Vec<String>, EditError> {
        self.objects_mut()
            .delete_objects(page_index, object_indices)
    }

    /// Forwarder for [`ObjectsMut::move_objects_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().move_objects_in_form`; forwarder: gui"
    )]
    pub fn move_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
        dx: f64,
        dy: f64,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.objects_mut()
            .move_objects_in_form(page_index, leaf_indices, dx, dy)
    }

    /// Forwarder for [`ObjectsMut::move_objects_each_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().move_objects_each_in_form`; forwarder: gui"
    )]
    pub fn move_objects_each_in_form(
        &mut self,
        page_index: usize,
        moves: &[(usize, f64, f64)],
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.objects_mut()
            .move_objects_each_in_form(page_index, moves)
    }

    /// Forwarder for [`ObjectsMut::delete_objects_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().delete_objects_in_form`; forwarder: gui"
    )]
    pub fn delete_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.objects_mut()
            .delete_objects_in_form(page_index, leaf_indices)
    }

    /// Forwarder for [`ObjectsMut::page_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().page_objects`; forwarder: gui"
    )]
    pub fn page_objects(
        &mut self,
        page_index: usize,
    ) -> Result<std::sync::Arc<crate::vector::PageObjects>, EditError> {
        self.objects_mut().page_objects(page_index)
    }

    /// Forwarder for [`ObjectsMut::copy_objects_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().copy_objects_in_form`; forwarder: gui"
    )]
    pub fn copy_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
    ) -> Result<ObjectClip, EditError> {
        self.objects_mut()
            .copy_objects_in_form(page_index, leaf_indices)
    }

    /// Forwarder for [`ObjectsMut::group_objects_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().group_objects_in_form`; forwarder: gui"
    )]
    pub fn group_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
    ) -> Result<FormGroupOutcome, EditError> {
        self.objects_mut()
            .group_objects_in_form(page_index, leaf_indices)
    }

    /// Forwarder for [`ObjectsMut::ungroup_form_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().ungroup_form_in_form`; forwarder: gui"
    )]
    pub fn ungroup_form_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
    ) -> Result<FormUngroupOutcome, EditError> {
        self.objects_mut()
            .ungroup_form_in_form(page_index, leaf_index)
    }

    /// Forwarder for [`ObjectsMut::set_object_paint_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().set_object_paint_in_form`; forwarder: gui"
    )]
    pub fn set_object_paint_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
        fill: Option<crate::annot_author::Color>,
        stroke: Option<crate::annot_author::Color>,
    ) -> Result<FormPaintOutcome, EditError> {
        self.objects_mut()
            .set_object_paint_in_form(page_index, leaf_indices, fill, stroke)
    }

    /// Forwarder for [`ObjectsMut::set_object_stroke_style_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().set_object_stroke_style_in_form`; forwarder: gui"
    )]
    pub fn set_object_stroke_style_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
        style: &StrokeStyle,
    ) -> Result<FormPaintOutcome, EditError> {
        self.objects_mut()
            .set_object_stroke_style_in_form(page_index, leaf_indices, style)
    }

    /// Forwarder for [`ObjectsMut::transform_objects_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().transform_objects_in_form`; forwarder: gui"
    )]
    pub fn transform_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
        matrix: Matrix,
        options: TransformOptions,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.objects_mut()
            .transform_objects_in_form(page_index, leaf_indices, matrix, options)
    }

    /// Forwarder for [`ObjectsMut::transform_objects_each_in_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().transform_objects_each_in_form`; forwarder: gui"
    )]
    pub fn transform_objects_each_in_form(
        &mut self,
        page_index: usize,
        transforms: &[(usize, Matrix)],
        options: TransformOptions,
    ) -> Result<FormSurgeryOutcome, EditError> {
        self.objects_mut()
            .transform_objects_each_in_form(page_index, transforms, options)
    }

    /// Forwarder for [`ObjectsMut::group_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().group_objects`; forwarder: gui"
    )]
    pub fn group_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<GroupOutcome, EditError> {
        self.objects_mut().group_objects(page_index, object_indices)
    }

    /// Forwarder for [`ObjectsMut::ungroup_form`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().ungroup_form`; forwarder: gui"
    )]
    pub fn ungroup_form(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<UngroupOutcome, EditError> {
        self.objects_mut().ungroup_form(page_index, object_index)
    }

    /// Forwarder for [`ObjectsMut::restack_objects`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().restack_objects`; forwarder: gui"
    )]
    pub fn restack_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        how: StackMove,
    ) -> Result<RestackOutcome, EditError> {
        self.objects_mut()
            .restack_objects(page_index, object_indices, how)
    }

    /// Forwarder for [`ObjectsMut::set_object_stroke_style`].
    #[deprecated(
        since = "0.194.0",
        note = "use `objects_mut().set_object_stroke_style`; forwarder: gui"
    )]
    pub fn set_object_stroke_style(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
        style: &StrokeStyle,
    ) -> Result<PaintOutcome, EditError> {
        self.objects_mut()
            .set_object_stroke_style(page_index, object_indices, style)
    }
}
