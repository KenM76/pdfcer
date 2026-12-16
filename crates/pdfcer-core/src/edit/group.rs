//! Grouping page objects into a form XObject and ungrouping a form
//! (pdfcer-gui request G280).

#[cfg(doc)]
use super::CommandKind;
use super::ObjectsMut;
use super::{EditError, EditSession};
use crate::object::Dict;
use crate::vector::GroupError;
use pdfcer_vector::group_shape::{GroupOutcome, UngroupOutcome};

impl EditSession {
    /// The `/Resources` a new group form needs; see
    /// [`pdfcer_vector::verbs::group::group_resources`].
    pub(super) fn group_resources(
        &self,
        page: &Dict,
        form_content: &[u8],
        resets: Vec<(Vec<u8>, Dict)>,
    ) -> Result<Dict, GroupError> {
        pdfcer_vector::verbs::group::group_resources(&self.graph(), page, form_content, resets)
    }
}

impl ObjectsMut<'_> {
    /// Group page objects into **one form XObject** painted by one `Do` —
    /// one command, one undo entry ([`CommandKind::GroupObjects`]). Indices
    /// are into [`Self::page_objects`]`(page_index).objects`; order and
    /// repeats do not matter.
    ///
    /// The group takes the front-most member's place in paint order. Each
    /// member's bytes move into the form wrapped in `q … Q` rebuilding the
    /// graphics state it was painted under, exactly as
    /// [`Self::restack_objects`] moves an object, so the page renders the
    /// same — except that a member which was *behind* an unselected object
    /// the front-most member is in front of now paints over it, as grouping
    /// does in every editor.
    ///
    /// The form has no `/Group` entry (it is not a transparency group), a
    /// `/BBox` enclosing its members' paint, `/Resources` naming only what
    /// its content uses, and a `/PieceInfo` `/pdfcer` marker
    /// ([`crate::vector::is_group_form`]). It is bound in the page's
    /// `/XObject` resources under a free `pdfcerG<n>` name.
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`GroupError::NoObjects`] for an empty list.
    /// - [`GroupError::MemberCannotJoin`] naming the first object that
    ///   cannot be gathered with the others: one under a different clip or
    ///   marked-content section (an `/OC` layer, a tagged element) than the
    ///   front-most member, or whose own bytes set one.
    /// - [`GroupError::NotInvertible`] under a degenerate transform.
    /// - [`crate::vector::VectorEditError::ObjectOutOfRange`] and
    ///   `OverlappingObjectSpans` (as [`GroupError::Edit`]).
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   and the encryption and certification guards.
    pub fn group_objects(
        &mut self,
        page_index: usize,
        object_indices: &[usize],
    ) -> Result<GroupOutcome, EditError> {
        pdfcer_vector::verbs::group::group_objects(&mut *self.session, page_index, object_indices)
            .map_err(EditError::from)
    }

    /// **Ungroup**: replace the `Do` painting a form XObject with the form's
    /// content — one command, one undo entry
    /// ([`CommandKind::UngroupForm`]). `object_index` is into
    /// [`Self::page_objects`]`(page_index).objects`.
    ///
    /// The content is written as the `Do` executed it (ISO 32000-1
    /// §8.10.1): inside `q … Q`, under the form's `/Matrix`, clipped to its
    /// `/BBox`, so the page renders the same. The clip is left out
    /// ([`UngroupOutcome::clipped`]) only for a group pdfcer made whose
    /// contents lie inside the box, which leaves the objects free to
    /// restack and regroup.
    ///
    /// Resources the content names are bound on the page: under the same
    /// name when the page has none or the same one, under a free
    /// `pdfcerU<n>` name (and renamed in the content) when the page's means
    /// something else.
    ///
    /// Works on any form, grouped by pdfcer or imported. A form painted
    /// more than once is inlined at this `Do` only and stays as it is
    /// everywhere else. The form object and its page resource entry are
    /// left in place.
    ///
    /// # Errors
    ///
    /// Nothing changes on any error.
    /// - [`GroupError::NotAForm`] when the object is not a `Do` of a form
    ///   XObject held as an indirect object.
    /// - [`GroupError::TransparencyGroup`] for a form with `/Group`.
    /// - [`GroupError::OptionalContent`] for a form with `/OC`.
    /// - [`GroupError::Unportable`] for a reference XObject, a form with no
    ///   `/BBox`, content that does not parse or is unbalanced, or an inline
    ///   image naming a colour space the page binds differently.
    /// - [`EditError::PageOutOfRange`], [`EditError::VectorEditNoContents`],
    ///   and the encryption and certification guards.
    pub fn ungroup_form(
        &mut self,
        page_index: usize,
        object_index: usize,
    ) -> Result<UngroupOutcome, EditError> {
        pdfcer_vector::verbs::group::ungroup_form(&mut *self.session, page_index, object_index)
            .map_err(EditError::from)
    }
}
