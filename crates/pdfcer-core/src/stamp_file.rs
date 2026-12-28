//! Acrobat-compatible stamp collection files (`Pass 288.0`): the reader and
//! name-tree planner live in `pdfcer_annot::stamp_file`; this module adds the
//! session verb that writes the name tree.

pub use pdfcer_annot::stamp_file::{
    CollectionWritten, StampCollection, StampEntry, plan_stamp_names, read, stamp_name_string,
};

/// Name the pages of an open session so the document becomes a stamp
/// collection (`Pass 288.0`).
///
/// `stamps[i]` names page `i` as `(internal, display)`. The category name is
/// the file's `/Info` `/Title` — set it with
/// [`OutputMut::set_info_field`](crate::edit::OutputMut::set_info_field); this verb owns the name tree
/// only, because a `/Title` is an ordinary metadata edit.
///
/// Entries past the last page are **skipped and reported** rather than
/// written: a name tree pointing at nothing is a stamp that appears in a
/// picker and then draws no page.
///
/// # Errors
///
/// [`crate::edit::EditError`] as [`crate::edit::PageOpsMut::set_named_pages`].
///
/// # Why this does not draw the stamps
///
/// A stamp's artwork **is a page**, and pdfcer already has every verb for
/// authoring pages. A function that also drew the artwork would be a second,
/// worse page-authoring API existing only here. The caller builds the pages
/// however it likes — imported, drawn, or an existing document's — and this
/// names them.
pub fn name_stamp_pages(
    session: &mut crate::edit::EditSession,
    stamps: &[(String, String)],
) -> Result<CollectionWritten, crate::edit::EditError> {
    let page_ids: Vec<pdfcer_model::object::ObjId> =
        pdfcer_model::page_tree::pages_in(&session.graph())
            .map(|ps| ps.iter().map(|p| p.id).collect())
            .unwrap_or_default();

    let (flat, written) = plan_stamp_names(&page_ids, stamps);

    session.page_ops_mut().set_named_pages(flat)?;

    Ok(written)
}
