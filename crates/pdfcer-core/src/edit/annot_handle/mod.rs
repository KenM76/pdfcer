//! The annotation feature handle: every markup and annotation verb, reached
//! as `session.annotations()` (queries) or `session.annotations_mut()` (edits),
//! and the reshape verbs as `session.annotation_shapes[_mut]()`.
//!
//! Each verb keeps a `#[deprecated]` forwarder of its old name on
//! [`EditSession`], deleted when `pdfcer-gui` reports the migration
//! (decision 234 item 3a).

mod create;
mod delete;
mod flags;
mod flatten;
mod forwarders;
mod media;
mod moving;
mod notes;
mod read;
mod reorder;
mod resize;
mod rotate;
mod shape_forwarders;
mod style;

use crate::edit::*;
use pdfcer_vector::verbs::shape_handle;

/// Read-only annotation queries on an [`EditSession`].
///
/// A `Copy` borrow; obtain it with [`EditSession::annotations`].
#[derive(Debug, Clone, Copy)]
pub struct Annotations<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Annotation edits on an [`EditSession`]: each verb commits one undoable
/// command, exactly as the session verb it replaced.
///
/// Obtain it with [`EditSession::annotations_mut`].
#[derive(Debug)]
pub struct AnnotationsMut<'a> {
    pub(in crate::edit) session: &'a mut EditSession,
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
        Annotations { session: self }
    }

    /// The annotation edits of this session.
    pub fn annotations_mut(&mut self) -> AnnotationsMut<'_> {
        AnnotationsMut { session: self }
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

/// Whether `id` is a ce dimension, which the move and rotate verbs refuse by
/// name; the dimension reader lives in core, so their bodies take this in.
fn is_ce_dimension(session: &EditSession, id: ObjId, target: &crate::annot::Annotation) -> bool {
    matches!(
        session.delegated_route_for(id, target),
        Some(AnnotationDeletionRoute::Dimension)
    )
}
