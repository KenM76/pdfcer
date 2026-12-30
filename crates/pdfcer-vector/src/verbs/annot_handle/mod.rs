//! The annotation feature handles, generic over the session that hosts them
//! (`pdfcer_core::edit::Annotations` and `AnnotationsMut` wrap these over
//! `EditSession`): every markup and annotation verb that needs no more of the
//! session than [`AnnotHost`] names.

mod bake;
mod batch;
mod batch_transform;
mod create;
mod delete;
mod ext;
mod flags;
mod flatten;
mod flatten_dimensions;
mod group;
mod media;
mod moving;
mod notes;
mod preview;
mod read;
mod reorder;
mod resize;
mod respan;
mod restyle;
mod rotate;
mod snap;
mod style;

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::verbs::AnnotEditError;
use pdfcer_dimension::verbs::DimensionEditError;
use pdfcer_forms::annot_author::{FileAttachmentSpec, MarkupSpec};
use pdfcer_forms::verbs::FormEditError;
use pdfcer_forms::verbs::annot_burn::AnnotBurnFault;
use pdfcer_forms::verbs::markup_author::{MarkupAuthorFault, MarkupAuthorHost};
use std::collections::BTreeSet;

use pdfcer_annot::annot::StampLabelParameters;
use pdfcer_annot::annot_change::{
    AnnotationDeletion, AnnotationDeletionRoute, AnnotationFlagsChange, AnnotationLayerChange,
    AnnotationMove, AnnotationOpenChange, AnnotationRotate, AnnotsReorder,
};
use pdfcer_annot::markup_note::MarkupNote;
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_forms::annot_author::restyle::{MarkupStyle, StyleEdit, TextAnnotStyle};
use pdfcer_forms::annot_author::{self, CaretSpec, ScreenSpec, SoundSpec, TextAnnotSpec};
use pdfcer_forms::verbs::annot_burn::AnnotBurn;
use pdfcer_forms::verbs::markup_author::{
    self as ma, MarkupNoteChange, ReplyAdded, TextAnnotOutcome,
};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::Stream;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::{AnnotKind, CommandKind};
use pdfcer_session::session::SessionCore;

use super::markup_style::MarkupStyleError;
use super::resize::ResizeError;
use crate::annot_outcome::{
    AnnotFlattenOutcome, AnnotFlattenRefusal, MarkupContentOutcome, MarkupStyleChange,
};
use crate::annot_review::{
    AnnotationResize, ResizeOptions, ReviewState, ReviewStateAdded, TextAnnotStyleChange,
};
use crate::markup_options::{MarkupOptions, MarkupOptionsError};
pub use batch::AnnotationBatchMove;
pub use batch_transform::AnnotationBatchOutcome;
use ext::AnnotHostExt;
use pdfcer_forms::verbs::annot_delete_guard::AnnotDeleteFault;

/// What the annotation handles need of the session beyond `SessionHost` and
/// the markup author's own hooks.
///
/// Every hook is something only the session type can say: the layer a verb's
/// additions are filed on, how a deletion is routed, and the verbs whose body
/// still uses session-only machinery.
pub trait AnnotHost: MarkupAuthorHost {
    /// The host's refusal type; every error the handles' bodies raise
    /// converts into it.
    type Error: From<AnnotEditError>
        + From<MarkupAuthorFault>
        + From<MarkupOptionsError>
        + From<MarkupStyleError>
        + From<ResizeError>
        + From<PageTreeError>
        + From<FormEditError>
        + From<AnnotBurnFault>
        + From<AnnotDeleteFault>
        + From<DimensionEditError>
        + From<pdfcer_annot::verbs::GroupEditError>
        + From<super::annot_restyle::RestyleError>
        + From<super::markup_reshape::ReshapeError>
        + From<pdfcer_annot::markup_note::MarkupDateError>
        + From<pdfcer_attach::verbs::AttachmentKeyRefusal>;

    /// Copy the annotations at `annotation_indices` of page `page_index` to
    /// a clip, with no page objects.
    ///
    /// # Errors
    ///
    /// Whatever the host's object copy refuses with.
    fn copy_annotation_selection(
        &self,
        page_index: usize,
        annotation_indices: &[usize],
    ) -> Result<crate::ObjectClip, <Self as AnnotHost>::Error>;

    /// Copy those annotations, then delete them, as one undo entry.
    ///
    /// # Errors
    ///
    /// Whatever the host's object cut refuses with.
    fn cut_annotation_selection(
        &mut self,
        page_index: usize,
        annotation_indices: &[usize],
    ) -> Result<crate::ObjectClip, <Self as AnnotHost>::Error>;

    /// Run the add verb `add`, then put what it added to page `page_index`
    /// on `layer` when there is one, as one undo entry.
    ///
    /// # Errors
    ///
    /// Whatever `add` or the layer marking refuses with.
    fn on_layer_if<T>(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        add: impl FnOnce(&mut Self) -> Result<T, <Self as AnnotHost>::Error>,
    ) -> Result<T, <Self as AnnotHost>::Error>;

    /// Whether deleting `annot_id` goes through another verb (a redaction
    /// mark or a ce dimension), and which.
    fn delegated_route_for(
        &self,
        annot_id: ObjId,
        target: &Annotation,
    ) -> Option<AnnotationDeletionRoute>;

    /// Delete `annot_id` through the verb `route` names.
    ///
    /// # Errors
    ///
    /// The delegate verb's refusals.
    fn delete_delegated(
        &mut self,
        annot_id: ObjId,
        route: AnnotationDeletionRoute,
    ) -> Result<(), <Self as AnnotHost>::Error>;

    /// The effective `/Rotate` of page `page_index`.
    ///
    /// # Errors
    ///
    /// A damaged page tree or an index past the end.
    fn page_rotation_at(&self, page_index: usize) -> Result<u16, <Self as AnnotHost>::Error>;

    /// Author a geometric markup as page content, wrapped in the marks the
    /// options ask for.
    ///
    /// # Errors
    ///
    /// The refusals of the content-authoring verb.
    fn add_markup_as_content(
        &mut self,
        page_index: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<MarkupContentOutcome, <Self as AnnotHost>::Error>;

    /// Author a file-attachment annotation (the attachment crate owns the
    /// body).
    ///
    /// # Errors
    ///
    /// The refusals of the attachment verb.
    fn add_file_attachment_annotation_inner(
        &mut self,
        page_index: usize,
        spec: &FileAttachmentSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, <Self as AnnotHost>::Error>;
}

/// Whether `id` is a ce dimension, which the move and rotate verbs refuse by
/// name.
fn is_ce_dimension<H: AnnotHost>(session: &H, id: ObjId, target: &Annotation) -> bool {
    matches!(
        session.delegated_route_for(id, target),
        Some(AnnotationDeletionRoute::Dimension)
    )
}

/// Read-only annotation queries; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Annotations<'a, H> {
    /// The borrowed host.
    session: &'a H,
}

impl<H> Clone for Annotations<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Annotations<'_, H> {}

impl<'a, H> Annotations<'a, H> {
    /// The annotation queries over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }

    /// The reshape previews over the same session.
    pub const fn shapes(self) -> super::shape_handle::AnnotationShapes<'a, H> {
        super::shape_handle::AnnotationShapes::new(self.session)
    }
}

/// Annotation edits over a mutable borrow of the host: each verb commits one
/// undo entry.
#[derive(Debug)]
pub struct AnnotationsMut<'a, H> {
    /// The borrowed host.
    pub session: &'a mut H,
}

impl<'a, H> AnnotationsMut<'a, H> {
    /// The annotation edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
