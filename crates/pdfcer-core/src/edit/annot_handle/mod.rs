//! The annotation feature handle: every markup and annotation verb, reached
//! as `session.annotations()` (queries) or `session.annotations_mut()` (edits),
//! and the reshape verbs as `session.annotation_shapes[_mut]()`.
//!
//! Each verb keeps a `#[deprecated]` forwarder of its old name on
//! [`EditSession`], deleted when `pdfcer-gui` reports the migration
//! (decision 234 item 3a).

mod forwarders;
mod host;
mod shape_forwarders;

use crate::edit::*;
use pdfcer_vector::verbs::{annot_handle, shape_handle};

/// Read-only annotation queries on an [`EditSession`].
///
/// A `Copy` borrow; obtain it with [`EditSession::annotations`]. The verbs
/// live on the generic handle in `pdfcer_vector::verbs::annot_handle`, which
/// this wraps so the session's own extension verbs can add methods to it.
#[derive(Debug, Clone, Copy)]
pub struct Annotations<'a> {
    pub(in crate::edit) inner: annot_handle::Annotations<'a, EditSession>,
}

/// Annotation edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::annotations_mut`].
#[derive(Debug)]
pub struct AnnotationsMut<'a> {
    pub(in crate::edit) inner: annot_handle::AnnotationsMut<'a, EditSession>,
}

impl<'a> std::ops::Deref for Annotations<'a> {
    type Target = annot_handle::Annotations<'a, EditSession>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> std::ops::Deref for AnnotationsMut<'a> {
    type Target = annot_handle::AnnotationsMut<'a, EditSession>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl std::ops::DerefMut for AnnotationsMut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

/// Read-only reshape previews for markup and ink annotations; the type lives
/// in `pdfcer_vector::verbs::shape_handle`.
///
/// A `Copy` borrow; obtain it with [`EditSession::annotation_shapes`].
pub type AnnotationShapes<'a> = shape_handle::AnnotationShapes<'a, EditSession>;

/// Reshape edits on markup vertices and ink strokes: each verb commits one
/// undoable command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::annotation_shapes_mut`].
pub type AnnotationShapesMut<'a> = shape_handle::AnnotationShapesMut<'a, EditSession>;

impl shape_handle::ReshapeHost for EditSession {
    type Error = EditError;
}

impl EditSession {
    /// The annotation queries of this session.
    pub fn annotations(&self) -> Annotations<'_> {
        Annotations {
            inner: annot_handle::Annotations::new(self),
        }
    }

    /// The annotation edits of this session.
    pub fn annotations_mut(&mut self) -> AnnotationsMut<'_> {
        AnnotationsMut {
            inner: annot_handle::AnnotationsMut::new(self),
        }
    }

    /// The reshape previews of this session.
    pub fn annotation_shapes(&self) -> AnnotationShapes<'_> {
        AnnotationShapes::new(self)
    }

    /// The reshape edits of this session.
    pub fn annotation_shapes_mut(&mut self) -> AnnotationShapesMut<'_> {
        AnnotationShapesMut::new(self)
    }
}
