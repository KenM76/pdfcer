//! Adding to and removing from a page's `/Annots` (ISO 32000-1 §7.7.3.3).

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::PageSlot;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::AnnotEditError as E;
use super::annots_array_is_shared;

/// The writes that append `new_ids` to a page's `/Annots`, in order. An
/// array another page shares is copied, so only this page gains them.
///
/// # Errors
///
/// [`AnnotEditError::NotADictionary`](E::NotADictionary) when the page is not
/// a dictionary; [`AnnotEditError::AnnotsNotAnArray`](E::AnnotsNotAnArray)
/// when its `/Annots` is neither an array nor a reference;
/// [`AnnotEditError::ObjectNumbersExhausted`](E::ObjectNumbersExhausted).
pub fn annots_append(
    core: &mut SessionCore,
    page_id: ObjId,
    new_ids: &[ObjId],
    slots: &[PageSlot],
) -> Result<Vec<ObjectWrite>, E> {
    let Some(Object::Dict(page)) = core.value(page_id) else {
        return Err(E::NotADictionary {
            id: page_id,
            key: "Annots",
        });
    };
    let mut page = page.clone();
    let (array, mut entries) = match page.get(b"Annots") {
        None => (None, Vec::new()),
        Some(Object::Array(entries)) => (None, entries.clone()),
        Some(Object::Reference(id)) => (Some(*id), entries_of(core, *id)),
        Some(_) => return Err(E::AnnotsNotAnArray { page: page_id }),
    };
    entries.extend(new_ids.iter().map(|id| Object::Reference(*id)));
    let entries = Object::Array(entries);

    let Some(array_id) = array else {
        page.insert(Name::from(b"Annots"), entries);
        return Ok(vec![core.dict_write(page_id, page)]);
    };
    if !annots_array_is_shared(core, array_id, slots) {
        return Ok(vec![core.object_write(array_id, entries)]);
    }
    let number = core.alloc_number().ok_or(E::ObjectNumbersExhausted)?;
    let copy = ObjId::new(number, 0);
    page.insert(Name::from(b"Annots"), Object::Reference(copy));
    let created = ObjectWrite {
        id: copy,
        before: None,
        after: Some(entries),
    };
    Ok(vec![created, core.dict_write(page_id, page)])
}

/// Drop `remove` from `page`'s `/Annots`. An inline array is edited in
/// `page`, for the caller to write; an indirect one comes back as its own
/// write.
#[must_use]
pub fn remove_from_annots(
    core: &SessionCore,
    page: &mut Dict,
    remove: &[ObjId],
) -> Option<ObjectWrite> {
    let kept = |entries: Vec<Object>| -> Object {
        let keep = |o: &Object| o.as_reference().is_none_or(|id| !remove.contains(&id));
        Object::Array(entries.into_iter().filter(keep).collect())
    };
    match page.get(b"Annots").cloned()? {
        Object::Array(entries) => {
            page.insert(Name::from(b"Annots"), kept(entries));
            None
        }
        Object::Reference(id) => Some(core.object_write(id, kept(entries_of(core, id)))),
        _ => None,
    }
}

/// The array `id` holds; empty when it holds anything else.
fn entries_of(core: &SessionCore, id: ObjId) -> Vec<Object> {
    core.value(id)
        .and_then(Object::as_array)
        .map(<[Object]>::to_vec)
        .unwrap_or_default()
}
