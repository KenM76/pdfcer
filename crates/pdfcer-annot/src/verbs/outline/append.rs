//! Appending imported subtrees to the top level, for document merge and
//! page insertion.

use std::collections::BTreeMap;

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::session::SessionCore;

use super::OutlineEditError;
use super::tree::{link, root_or_new};

/// Splice the items `new_top`, staged in `scratch`, onto the end of the
/// top-level chain, creating `/Outlines` if absent. Commits nothing.
///
/// The root's `/Count` (visible items at every level, ISO 32000-1 §12.3.3
/// Table 152) grows by what the arrivals' own counts declare visible.
///
/// # Errors
///
/// `NotADictionary` for an unusable catalog, `ObjectNumbersExhausted`.
pub fn append_outline_items(
    core: &mut SessionCore,
    new_top: &[ObjId],
    scratch: &mut BTreeMap<ObjId, Object>,
) -> Result<(), OutlineEditError> {
    let (Some(&first), Some(&last)) = (new_top.first(), new_top.last()) else {
        return Ok(());
    };
    let found = root_or_new(core, scratch)?;
    if let Some((id, catalog)) = found.new_catalog {
        scratch.insert(id, Object::Dict(catalog));
    }
    let (root_id, mut root) = (found.id, found.dict);

    if let Some(prev) = link(&root, b"Last") {
        edit(core, scratch, prev, |d| point(d, b"Next", first));
        edit_staged(scratch, first, |d| point(d, b"Prev", prev));
    } else {
        point(&mut root, b"First", first);
    }
    let mut visible = 0i64;
    for id in new_top {
        edit_staged(scratch, *id, |d| {
            point(d, b"Parent", root_id);
            if let Some(Object::Integer(n)) = d.get(b"Count") {
                visible = visible.saturating_add((*n).max(0));
            }
        });
        visible = visible.saturating_add(1);
    }
    point(&mut root, b"Last", last);
    let existing = match root.get(b"Count") {
        Some(Object::Integer(n)) => *n,
        _ => 0,
    };
    root.insert(
        Name::from(b"Count"),
        Object::Integer(existing.saturating_add(visible)),
    );
    scratch.insert(root_id, Object::Dict(root));
    Ok(())
}

/// Point `d`'s `key` at `to`.
fn point(d: &mut Dict, key: &[u8], to: ObjId) {
    d.insert(Name::from(key), Object::Reference(to));
}

/// Apply `f` to the dictionary `scratch` stages for `id`, if any.
fn edit_staged(scratch: &mut BTreeMap<ObjId, Object>, id: ObjId, f: impl FnOnce(&mut Dict)) {
    if let Some(Object::Dict(d)) = scratch.get_mut(&id) {
        f(d);
    }
}

/// [`edit_staged`], staging `id`'s session value first when it has none.
fn edit(
    core: &SessionCore,
    scratch: &mut BTreeMap<ObjId, Object>,
    id: ObjId,
    f: impl FnOnce(&mut Dict),
) {
    if !scratch.contains_key(&id)
        && let Some(value @ Object::Dict(_)) = core.value(id)
    {
        scratch.insert(id, value.clone());
    }
    edit_staged(scratch, id, f);
}
