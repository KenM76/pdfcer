//! The annotation feature handle: every markup and annotation verb, reached
//! as `session.annotations()` (queries) or `session.annotations_mut()` (edits),
//! the reshape verbs as `session.annotations[_mut]().shapes()`, and the 3D verbs as
//! `session.annotations_mut().three_d()`.

mod host;

use crate::edit::*;
use pdfcer_vector::verbs::{annot_handle, shape_handle};

/// Read-only annotation queries on an [`EditSession`]: the generic handle in
/// `pdfcer_vector::verbs::annot_handle` over this session.
///
/// A `Copy` borrow; obtain it with [`EditSession::annotations`].
pub type Annotations<'a> = annot_handle::Annotations<'a, EditSession>;

/// Annotation edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::annotations_mut`].
#[derive(Debug)]
pub struct AnnotationsMut<'a> {
    pub(in crate::edit) inner: annot_handle::AnnotationsMut<'a, EditSession>,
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
/// A `Copy` borrow; obtain it with `session.annotations().shapes()`.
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
        Annotations::new(self)
    }

    /// The annotation edits of this session.
    pub fn annotations_mut(&mut self) -> AnnotationsMut<'_> {
        AnnotationsMut {
            inner: annot_handle::AnnotationsMut::new(self),
        }
    }

    /// Deprecated: use `session.annotations().shapes()`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.annotations().shapes(); forwarder: gui"
    )]
    pub fn annotation_shapes(&self) -> AnnotationShapes<'_> {
        self.annotations().shapes()
    }

    /// Deprecated: use `session.annotations_mut().shapes()`.
    #[deprecated(
        since = "0.203.0",
        note = "use session.annotations_mut().shapes(); forwarder: gui"
    )]
    pub fn annotation_shapes_mut(&mut self) -> AnnotationShapesMut<'_> {
        self.annotations_mut().shapes()
    }
}

impl<'a> AnnotationsMut<'a> {
    /// The reshape edits of this session.
    pub fn shapes(self) -> AnnotationShapesMut<'a> {
        AnnotationShapesMut::new(self.inner.session)
    }
}
