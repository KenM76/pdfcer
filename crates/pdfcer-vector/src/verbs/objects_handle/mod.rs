//! The vector-object feature handles, generic over the session that hosts
//! them (`pdfcer_core::edit::Objects` and `ObjectsMut` are these over
//! `EditSession`): listing, moving, transforming, copying, cutting,
//! deleting and painting page objects.

mod clip;
mod delete;
mod form_copy;
mod form_group;
mod form_paint;
mod form_transform;
mod group;
mod listing;
mod marks;
mod moving;
mod paint;
mod paste;
mod restack;
mod snap;
mod stroke_style;
mod transform;
mod unshare;

pub use unshare::UnshareFormReport;

use pdfcer_annot::style::Color;

use super::ObjectEditError;
use super::cut::{CutHost, CutSelectionError};
use crate::annot_outcome::PasteOutcome;
use crate::{FormSurgeryOutcome, PaintOutcome, TransformOutcome};

/// What the object handles need of the session: the object and cut hooks
/// plus the refusal type every verb's error converts into.
pub trait ObjectsHost: CutHost {
    /// The host's refusal type.
    type Error: From<ObjectEditError> + From<CutSelectionError<Self::Refusal>>;

    /// Paste `clip` onto page `page_index` at `at`, placing everything pasted
    /// on `layer` when given, as one undo entry.
    ///
    /// The paste is session-bound: it wraps the layer section, runs the paste
    /// under one grouped command when the clip carries ce-dimension anchors,
    /// and records the anchors' resolutions for the host's anchor report.
    ///
    /// # Errors
    ///
    /// The host's paste refusals: the encryption and certification guards, a
    /// missing page, an unreadable clip, an unregistered `layer`.
    fn paste_on_layer(
        &mut self,
        page_index: usize,
        clip: &crate::ObjectClip,
        at: crate::Matrix,
        layer: Option<pdfcer_model::object::ObjId>,
    ) -> Result<PasteOutcome, Self::Error>;
}

/// Read-only object verbs; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Objects<'a, H> {
    /// The borrowed host.
    session: &'a H,
}

impl<H> Clone for Objects<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for Objects<'_, H> {}

impl<'a, H> Objects<'a, H> {
    /// The object queries over `session`.
    pub const fn new(session: &'a H) -> Self {
        Self { session }
    }
}

/// Object edits over a mutable borrow of the host.
#[derive(Debug)]
pub struct ObjectsMut<'a, H> {
    /// The borrowed host.
    session: &'a mut H,
}

impl<'a, H> ObjectsMut<'a, H> {
    /// The object edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }

    /// The path node edits over the same session.
    pub const fn nodes(self) -> super::node_handle::NodesMut<'a, H> {
        super::node_handle::NodesMut::new(self.session)
    }
}
