//! Resolving a destination to the object a `/Dest` entry holds.

use pdfcer_model::object::Object;
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::session::SessionCore;

use super::OutlineEditError;
use crate::outline::{DestView, Destination, dest_array};
use crate::verbs::AnnotEditError;

/// The explicit array (ISO 32000-1 §12.3.2.2) for `view` of a page.
///
/// # Errors
///
/// `PageTree`, `PageOutOfRange`, or `UnsupportedDestination` for a view
/// pdfcer does not author.
pub fn page_destination(
    core: &SessionCore,
    page_index: usize,
    view: &DestView,
) -> Result<Vec<Object>, OutlineEditError> {
    let slots = page_slots(core)?;
    let slot = slots
        .get(page_index)
        .ok_or(AnnotEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?;
    dest_array(slot.id, view).map_err(|kind| OutlineEditError::UnsupportedDestination { kind })
}

/// The explicit array for `destination`, refusing every kind but a page. An
/// unwalkable page tree reads as a document with no pages.
///
/// # Errors
///
/// `PageOutOfRange` or `UnsupportedDestination`.
pub fn explicit_destination(
    core: &SessionCore,
    destination: &Destination,
) -> Result<Vec<Object>, OutlineEditError> {
    let Destination::Page { page_index, view } = destination else {
        return Err(OutlineEditError::UnsupportedDestination {
            kind: destination.kind_token(),
        });
    };
    page_destination(core, *page_index, view).map_err(|e| match e {
        OutlineEditError::Annot(AnnotEditError::PageTree(_)) => AnnotEditError::PageOutOfRange {
            index: *page_index,
            count: 0,
        }
        .into(),
        e => e,
    })
}
