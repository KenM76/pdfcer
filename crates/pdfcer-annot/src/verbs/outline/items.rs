//! Adding, retitling, opening and deleting outline items.

use std::collections::BTreeMap;

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;

use super::error::{not_a_dictionary, not_found};
use super::scratch::{Scratch, Slot};
use super::tree::{
    alloc, count_chain, dict_of, is_under_root, link, outline_root, placed_item, root_or_new,
    subtree, visible_count, visible_delta,
};
use super::{OutlineEditError, check_editable, explicit_destination};
use crate::outline::Destination;

/// Commit `objects` as one undo entry of `kind`.
pub(super) fn commit_writes<H: SessionHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    objects: Vec<ObjectWrite>,
) {
    let command = Command {
        kind,
        objects,
        removals: Vec::new(),
        trailer: None,
    };
    apply::commit(host, command);
}

/// Workspace-internal body of `OutlineItemsMut::set_outline_title`.
///
/// # Errors
///
/// As that verb.
pub fn set_outline_title<H: SessionHost + ?Sized>(
    host: &mut H,
    item_id: ObjId,
    title: &str,
) -> Result<(), OutlineEditError> {
    let core = host.core();
    check_editable(core)?;
    let mut updated = dict_of(core, item_id)
        .ok_or_else(|| not_a_dictionary(item_id, "Title"))?
        .clone();
    updated.insert(
        Name::from(b"Title"),
        Object::String(encode_text_string(title)),
    );
    let write = core.object_write(item_id, Object::Dict(updated));
    commit_writes(host, CommandKind::EditOutlineItem, vec![write]);
    Ok(())
}

/// Workspace-internal body of `OutlineItemsMut::delete_outline_item`.
///
/// # Errors
///
/// As that verb.
pub fn delete_outline_item<H: SessionHost + ?Sized>(
    host: &mut H,
    item_id: ObjId,
) -> Result<usize, OutlineEditError> {
    let core = host.core();
    check_editable(core)?;
    let item = dict_of(core, item_id).ok_or_else(|| not_a_dictionary(item_id, "Title"))?;
    // Only the outline root has no `/Parent` (Table 152).
    let parent =
        link(item, b"Parent").ok_or(OutlineEditError::OutlineRootIsNotAnItem { id: item_id })?;

    // A page also carries `/Parent`, so the whole subtree is guarded, not
    // just the entry.
    let doomed = subtree(core, item_id);
    if let Some(id) = core.first_in_page_tree(&doomed)? {
        return Err(OutlineEditError::FieldObjectIsInPageTree {
            name: "the outline item".to_owned(),
            object: id.num,
        });
    }

    let mut scratch = Scratch::new(core);
    scratch.unlink(Slot {
        parent,
        prev: link(item, b"Prev"),
        next: link(item, b"Next"),
    });
    // With no outline in the catalog, the walk runs to the end of `/Parent`.
    let root = outline_root(core).map_or(ObjId::new(0, 0), |(id, _)| id);
    let lost = visible_delta(visible_count(core, item_id));
    scratch.adjust_counts(count_chain(core, parent, root), lost.saturating_neg());

    let command = Command {
        kind: CommandKind::EditOutlineItem,
        objects: scratch.into_writes(),
        removals: doomed
            .iter()
            .map(|id| Removal {
                id: *id,
                was_deleted: core.deleted.contains(id),
                is_deleted: true,
            })
            .collect(),
        trailer: None,
    };
    apply::commit(host, command);
    Ok(doomed.len())
}

/// Workspace-internal body of `OutlineItemsMut::add_outline_item`. `named`
/// is the object a referrer writes to name a destination, if defined.
///
/// # Errors
///
/// As that verb.
pub fn add_outline_item<H: SessionHost + ?Sized>(
    host: &mut H,
    parent: Option<ObjId>,
    title: &str,
    destination: Option<&Destination>,
    named: &dyn Fn(&H, &[u8]) -> Option<Object>,
) -> Result<ObjId, OutlineEditError> {
    check_editable(host.core())?;
    // Resolved before anything is allocated, so a refusal changes nothing.
    let dest = destination
        .map(|d| dest_object(host, d, named))
        .transpose()?;

    let core = host.core_mut();
    let root = root_or_new(core, &BTreeMap::new())?;
    let new_id = alloc(core)?;
    let core = &*core;
    let parent = parent.unwrap_or(root.id);
    let prev = if parent == root.id {
        link(&root.dict, b"Last")
    } else {
        dict_of(core, parent)
            .filter(|_| is_under_root(core, parent, root.id))
            .map(|d| link(d, b"Last"))
            .ok_or_else(|| not_found(parent))?
    };
    if let Some(prev) = prev.filter(|p| dict_of(core, *p).is_none()) {
        return Err(not_found(prev));
    }

    let mut item = Dict::new();
    item.insert(
        Name::from(b"Title"),
        Object::String(encode_text_string(title)),
    );
    item.insert(Name::from(b"Parent"), Object::Reference(parent));
    if let Some(dest) = dest {
        item.insert(Name::from(b"Dest"), dest);
    }

    let mut scratch = Scratch::new(core);
    if let Some((id, catalog)) = root.new_catalog {
        scratch.put(id, catalog);
    }
    scratch.put(root.id, root.dict);
    scratch.put(new_id, item);
    let next = None;
    scratch.splice(new_id, Slot { parent, prev, next });
    scratch.adjust_counts(count_chain(core, parent, root.id), 1);

    let objects = scratch.into_writes();
    commit_writes(host, CommandKind::AddOutlineItem, objects);
    Ok(new_id)
}

/// The `/Dest` value for a new item. A named destination is written as its
/// key, so it survives the page moves it exists to survive (§12.3.2.3).
fn dest_object<H: SessionHost + ?Sized>(
    host: &H,
    destination: &Destination,
    named: &dyn Fn(&H, &[u8]) -> Option<Object>,
) -> Result<Object, OutlineEditError> {
    match destination {
        Destination::Named { name } => {
            named(host, name).ok_or_else(|| OutlineEditError::NamedDestinationNotFound {
                name: String::from_utf8_lossy(name).into_owned(),
            })
        }
        other => explicit_destination(host.core(), other).map(Object::Array),
    }
}

/// Workspace-internal body of `OutlineItemsMut::set_outline_open`.
///
/// # Errors
///
/// As that verb.
pub fn set_outline_open<H: SessionHost + ?Sized>(
    host: &mut H,
    item_id: ObjId,
    open: bool,
) -> Result<bool, OutlineEditError> {
    let core = host.core();
    check_editable(core)?;
    let placed = placed_item(core, item_id, "Count")?;
    let current = match placed.dict.get(b"Count") {
        Some(Object::Integer(n)) if *n != 0 && (*n > 0) != open => *n,
        // A leaf, or already as asked.
        _ => return Ok(false),
    };
    // Flipping the sign reveals or hides exactly the magnitude: a closed
    // node contributes 1 to its parent, an open one `1 + magnitude`.
    let magnitude = current.saturating_abs();
    let signed = if open {
        magnitude
    } else {
        magnitude.saturating_neg()
    };
    let mut flipped = placed.dict;
    flipped.insert(Name::from(b"Count"), Object::Integer(signed));

    let mut scratch = Scratch::new(core);
    scratch.put(item_id, flipped);
    scratch.adjust_counts(count_chain(core, placed.parent, placed.root), signed);
    let objects = scratch.into_writes();
    if objects.is_empty() {
        return Ok(false);
    }
    commit_writes(host, CommandKind::EditOutlineItem, objects);
    Ok(true)
}
