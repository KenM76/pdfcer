//! The vector-object feature handles, generic over the session that hosts
//! them (`pdfcer_core::edit::Objects` and `ObjectsMut` are these over
//! `EditSession`): listing, moving, transforming, copying, cutting,
//! deleting and painting page objects.

mod clip;
mod delete;
mod listing;
mod moving;
mod paint;
mod transform;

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
}

/// Read-only object verbs; a `Copy` borrow of the host.
#[derive(Debug)]
pub struct Objects<'a, H> {
    /// The borrowed host.
    pub session: &'a H,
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
    pub session: &'a mut H,
}

impl<'a, H> ObjectsMut<'a, H> {
    /// The object edits over `session`.
    pub const fn new(session: &'a mut H) -> Self {
        Self { session }
    }
}
