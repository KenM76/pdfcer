//! The catalog's associated-files array, kept in step with a detach.

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// Drop every reference to the file specification `spec` from the catalog's
/// `/AF` array (ISO 32000-2 §14.13.3, Table 29), so the array never points
/// at an object the same command frees.
///
/// A direct array is edited in `catalog`; an indirect one is returned as a
/// write to its own object. Table 29 defines `/AF` as "one or more" file
/// specifications, so an array left empty takes the optional key with it,
/// and an indirect one is returned as an object to free. `/AF` on any other
/// holder (§14.13.4 to §14.13.9) is not searched.
pub(super) fn unlist(
    core: &SessionCore,
    catalog: &mut Dict,
    spec: ObjId,
) -> (Option<ObjectWrite>, Option<ObjId>) {
    let (array_id, items) = match catalog.get(b"AF") {
        Some(Object::Array(items)) => (None, items),
        Some(Object::Reference(id)) => match core.value(*id) {
            Some(Object::Array(items)) => (Some(*id), items),
            _ => return (None, None),
        },
        _ => return (None, None),
    };
    let kept: Vec<Object> = items
        .iter()
        .filter(|item| **item != Object::Reference(spec))
        .cloned()
        .collect();
    if kept.len() == items.len() {
        return (None, None);
    }
    match (array_id, kept.is_empty()) {
        (None, false) => {
            catalog.insert(Name::from(b"AF"), Object::Array(kept));
            (None, None)
        }
        (Some(id), false) => (Some(core.object_write(id, Object::Array(kept))), None),
        (array_id, true) => {
            catalog.remove(b"AF");
            (None, array_id)
        }
    }
}
