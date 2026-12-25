//! Grouping and ungrouping **inside** a form XObject: groups within groups.
//! The bodies are `pdfcer_vector::verbs::form_group`.

#[cfg(doc)]
use super::{CommandKind, EditSession};
use super::{EditError, ObjectsMut};
#[cfg(doc)]
use crate::vector::{FormLeaf, GroupError};
use pdfcer_vector::group_shape::{FormGroupOutcome, FormUngroupOutcome};

impl ObjectsMut<'_> {
    /// Group objects that are **inside a form XObject** into a new form
    /// painted from that form — a group within a group. One command, one
    /// undo entry ([`CommandKind::GroupObjects`]).
    ///
    /// `leaf_indices` index [`crate::vector::PageObjects::leaves`] and must
    /// all lie in one invocation of one form, as for
    /// `Self::move_objects_in_form`. The new group is built exactly as
    /// [`Self::group_objects`] builds one and is bound in the containing
    /// form's own `/Resources`. The members stay leaves; their
    /// [`FormLeaf::containment`] gains the new group as its last entry.
    ///
    /// The edit is in place: it changes every place the containing form is
    /// drawn, and the outcome says how many (decision 076;
    /// [`EditSession::unshare_form`] is the operator's option). Every one of them
    /// renders as before.
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`GroupError::NoObjects`] for an empty list.
    /// - [`EditError::FormLeafOutOfRange`] and
    ///   [`EditError::FormLeafSelectionSpansForms`].
    /// - [`EditError::FormInheritsResources`] when the containing form has
    ///   no `/Resources` of its own to bind the group in.
    /// - [`GroupError::TooDeep`] when the members are already
    ///   [`pdfcer_model::content::MAX_FORM_DEPTH`] forms deep.
    /// - [`GroupError::MemberCannotJoin`] and [`GroupError::NotInvertible`],
    ///   as [`Self::group_objects`]; the index is the member's index in the
    ///   form's own content.
    /// - [`EditError::PageOutOfRange`] and the encryption and certification
    ///   guards.
    pub fn group_objects_in_form(
        &mut self,
        page_index: usize,
        leaf_indices: &[usize],
    ) -> Result<FormGroupOutcome, EditError> {
        pdfcer_vector::verbs::form_group::group_objects_in_form(
            &mut *self.session,
            page_index,
            leaf_indices,
        )
        .map_err(EditError::from)
    }

    /// **Ungroup inside a form**: dissolve the form the leaf at `leaf_index`
    /// is directly inside, writing its content into the form that paints
    /// it. One command, one undo entry ([`CommandKind::UngroupForm`]).
    ///
    /// The content is written as the `Do` executed it, as
    /// [`Self::ungroup_form`] writes it, and the resources it names are
    /// bound in the containing form's `/Resources`. When the leaf's form is
    /// painted by the page itself this *is* [`Self::ungroup_form`] at that
    /// object, and [`FormUngroupOutcome::container`] is `None`.
    ///
    /// The edit is in place: it changes every place the containing form is
    /// drawn, and the outcome says how many (decision 076). A form painted
    /// more than once inside its container is inlined at this `Do` only.
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`EditError::FormLeafOutOfRange`].
    /// - [`GroupError::TransparencyGroup`], [`GroupError::OptionalContent`]
    ///   and [`GroupError::Unportable`], as [`Self::ungroup_form`]; also
    ///   `Unportable` when the form's `Do` cannot be found in its container.
    /// - [`EditError::FormInheritsResources`] when the containing form has
    ///   no `/Resources` of its own.
    /// - [`EditError::PageOutOfRange`] and the encryption and certification
    ///   guards.
    pub fn ungroup_form_in_form(
        &mut self,
        page_index: usize,
        leaf_index: usize,
    ) -> Result<FormUngroupOutcome, EditError> {
        pdfcer_vector::verbs::form_group::ungroup_form_in_form(
            &mut *self.session,
            page_index,
            leaf_index,
        )
        .map_err(EditError::from)
    }
}
