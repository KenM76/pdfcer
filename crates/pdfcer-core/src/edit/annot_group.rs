//! Grouping markup annotations (ISO 32000-1 §12.5.6.2: `/IRT` to a primary
//! with `/RT /Group`) and dissolving such a group (pdfcer-gui request G280).
//! The bodies are `pdfcer_annot::verbs::group`; this file is the session surface.

use super::{AnnotationsMut, EditError, EditSession};
use crate::object::{Dict, ObjId};
use pdfcer_annot::verbs::{self as body, GroupEditError};
pub use pdfcer_annot::verbs::{AnnotationGroupChange, AnnotationGroupError, GroupNesting};

impl From<GroupEditError> for EditError {
    fn from(e: GroupEditError) -> Self {
        match e {
            GroupEditError::Annot(e) => e.into(),
            GroupEditError::Group(e) => Self::AnnotationGroup(e),
        }
    }
}

impl AnnotationsMut<'_> {
    /// Group markup annotations under `primary`: each of `members` gets
    /// `/IRT primary` and `/RT /Group` (ISO 32000-1 §12.5.6.2, PDF 1.6) —
    /// one command, one undo entry ([`CommandKind::GroupAnnotations`]).
    /// Repeats in `members` are ignored; a member already grouped under
    /// `primary` is left as it is and not reported.
    ///
    /// Nothing else is written. A conforming reader takes the group's
    /// `Contents`, `T`, `M`, `C`, `Popup`, `CreationDate`, `Subj` and `Open`
    /// from the primary and ignores the members' own, which stay in the
    /// file and are in force again after [`Self::ungroup_annotations`].
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`AnnotationGroupError`] (as [`EditError::AnnotationGroup`]), naming
    ///   the first annotation that cannot take part.
    /// - [`EditError::AnnotationNotFound`] for an id on no page.
    /// - [`EditError::DocumentEncrypted`] and the certification gate.
    pub fn group_annotations(
        &mut self,
        primary: ObjId,
        members: &[ObjId],
    ) -> Result<AnnotationGroupChange, EditError> {
        body::group_annotations(self.session, &is_dimension, primary, members)
            .map_err(EditError::from)
    }

    /// Put whole groups under one primary: each of `others` brings the
    /// group it is in, primary and members, or itself when it is in none.
    /// `primary` may be a member too; its group's primary is the one kept.
    /// One command, one undo entry ([`CommandKind::GroupAnnotations`]).
    ///
    /// ISO 32000-1 §12.5.6.2 has no group of groups, so the file holds one
    /// flat group either way. With [`GroupNesting::Recorded`] every
    /// annotation of a merged group, the primary's own included, also
    /// records that group in a pdfcer-private entry, and
    /// [`Self::ungroup_annotations`] puts the groups back instead of
    /// releasing their members; the outcome discloses this. `members` is
    /// every annotation written. Nothing to merge writes nothing.
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`AnnotationGroupError`]: `NoMembers`, `NotMarkup`, `CeDimension`,
    ///   `DifferentPage`, and `AlreadyLinked` for a reply or for a primary
    ///   that is itself a reply.
    /// - [`EditError::AnnotationNotFound`] for an id on no page.
    /// - [`EditError::DocumentEncrypted`] and the certification gate.
    pub fn merge_annotation_groups(
        &mut self,
        primary: ObjId,
        others: &[ObjId],
        nesting: GroupNesting,
    ) -> Result<AnnotationGroupChange, EditError> {
        body::merge_annotation_groups(self.session, &is_dimension, primary, others, nesting)
            .map_err(EditError::from)
    }

    /// Dissolve the annotation group `annotation` belongs to, named by its
    /// primary or any member: `/IRT` and `/RT` are removed from every
    /// subordinate — one command, one undo entry
    /// ([`CommandKind::UngroupAnnotations`]). Replies (`/RT /R`, or `/IRT`
    /// alone) are not group links and are left alone.
    ///
    /// A subordinate that [`Self::merge_annotation_groups`] recorded an
    /// earlier group on goes back under that group's primary instead, so
    /// one call dissolves one level; `restored` names the groups put back.
    /// A recorded primary that is no longer in the document releases its
    /// annotation, and that is disclosed.
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`AnnotationGroupError::NotGrouped`] when it is in no group.
    /// - [`EditError::AnnotationNotFound`] for an id on no page.
    /// - [`EditError::DocumentEncrypted`] and the certification gate.
    pub fn ungroup_annotations(
        &mut self,
        annotation: ObjId,
    ) -> Result<AnnotationGroupChange, EditError> {
        body::ungroup_annotations(self.session, annotation).map_err(EditError::from)
    }
}

/// The ce dimension reader lives in core, so the bodies take it in.
fn is_dimension(session: &EditSession, id: ObjId, dict: &Dict) -> bool {
    session.is_ce_dimension(id, dict)
}
