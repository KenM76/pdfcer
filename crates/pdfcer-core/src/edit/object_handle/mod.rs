//! The vector-object feature handle: listing, moving, transforming,
//! copying, pasting, deleting, painting, grouping and restacking page
//! objects, reached as `session.objects()` (previews and copies) or
//! `session.objects_mut()` (edits). Path node editing is on `nodes_mut()`.

mod clip;
mod host;

use crate::edit::*;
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
