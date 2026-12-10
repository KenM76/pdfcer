//! Copying, cutting and pasting an outline item with its subtree.

use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::apply::{MAX_UNDO_DEPTH, SessionHost};
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::error::not_found;
use super::items::{add_outline_item, commit_writes, delete_outline_item, set_outline_open};
use super::tree::{dict_of, link, outline_root};
use super::{OutlineEditError, check_encryption};
use crate::outline::{Destination, OutlineClip, OutlineClipItem, OutlineItem, read_outline};
use crate::outline_change::{OutlinePasteOutcome, OutlinePlacement};

/// Workspace-internal body of `OutlineItems::copy_outline_item`.
///
/// # Errors
///
/// As that verb.
pub fn copy_outline_item(
    core: &SessionCore,
    item_id: ObjId,
) -> Result<OutlineClip, OutlineEditError> {
    let outline = read_outline(core);
    let found = find_item(&outline.items, item_id).ok_or_else(|| not_found(item_id))?;
    Ok(OutlineClip::new(vec![OutlineClipItem::from_item(found)]))
}

/// Find an item by id anywhere in a read outline.
fn find_item(items: &[OutlineItem], id: ObjId) -> Option<&OutlineItem> {
    items.iter().find_map(|item| {
        if item.id == id {
            return Some(item);
        }
        find_item(&item.children, id)
    })
}

/// Workspace-internal body of `OutlineItemsMut::cut_outline_item`.
///
/// # Errors
///
/// As that verb.
pub fn cut_outline_item<H: SessionHost + ?Sized>(
    host: &mut H,
    item_id: ObjId,
) -> Result<OutlineClip, OutlineEditError> {
    check_encryption(host.core())?;
    let clip = copy_outline_item(host.core(), item_id)?;
    delete_outline_item(host, item_id)?;
    let _ = fold::coalesce(host, 1, CommandKind::CutSelection);
    Ok(clip)
}

/// Workspace-internal body of `OutlineItemsMut::paste_outline_item`.
///
/// # Errors
///
/// As that verb.
pub fn paste_outline_item<H: SessionHost + ?Sized>(
    host: &mut H,
    clip: &OutlineClip,
    placement: OutlinePlacement,
) -> Result<OutlinePasteOutcome, OutlineEditError> {
    let mut outcome = OutlinePasteOutcome::default();
    if clip.is_empty() {
        return Ok(outcome);
    }
    // Each bookmark is planned as an add and a set-open.
    let targets = clip.len().saturating_mul(2);
    if targets > MAX_UNDO_DEPTH {
        return Err(OutlineEditError::SelectionTooLargeForOneUndo {
            targets,
            limit: MAX_UNDO_DEPTH,
        });
    }
    let pages = page_slots(host.core())?.len();
    let parent = match placement {
        OutlinePlacement::FirstChild { parent } | OutlinePlacement::LastChild { parent } => parent,
        OutlinePlacement::Before { sibling } | OutlinePlacement::After { sibling } => {
            parent_of(host.core(), sibling)
        }
    };
    // Measured, not counted: `set_outline_open` does not always commit.
    let depth_before = host.core().undo.len();
    for item in &clip.items {
        paste_subtree(host, item, parent, pages, &mut outcome)?;
    }
    let committed = host.core().undo.len().saturating_sub(depth_before);
    let _ = fold::coalesce(host, committed, CommandKind::PasteOutlineItem);
    Ok(outcome)
}

/// The parent of an outline item, or `None` when it is top level.
fn parent_of(core: &SessionCore, item_id: ObjId) -> Option<ObjId> {
    let parent = link(dict_of(core, item_id)?, b"Parent")?;
    let root = outline_root(core).map(|(id, _)| id);
    (root != Some(parent)).then_some(parent)
}

/// Paste one bookmark and its descendants, depth first.
fn paste_subtree<H: SessionHost + ?Sized>(
    host: &mut H,
    item: &OutlineClipItem,
    parent: Option<ObjId>,
    pages: usize,
    outcome: &mut OutlinePasteOutcome,
) -> Result<(), OutlineEditError> {
    let destination = item
        .destination
        .as_ref()
        .filter(|d| matches!(d, Destination::Page { page_index, .. } if *page_index < pages));
    if item.destination.is_some() && destination.is_none() {
        outcome.destinations_dropped = outcome.destinations_dropped.saturating_add(1);
    }
    let id = add_outline_item(host, parent, &item.title, destination, &|_, _| None)?;
    outcome.items_pasted = outcome.items_pasted.saturating_add(1);
    paint(host, id, item);
    for child in &item.children {
        paste_subtree(host, child, Some(id), pages, outcome)?;
    }
    // Last, because the sign of `/Count` records the open state and an item
    // with no children has no count.
    if item.open && !item.children.is_empty() {
        set_outline_open(host, id, true)?;
    }
    Ok(())
}

/// Write a pasted item's `/C` and `/F`, which have no setter of their own.
fn paint<H: SessionHost + ?Sized>(host: &mut H, id: ObjId, item: &OutlineClipItem) {
    if item.color.is_none() && item.style_flags.is_none() {
        return;
    }
    let Some(mut updated) = dict_of(host.core(), id).cloned() else {
        return;
    };
    if let Some(rgb) = item.color {
        let rgb = rgb.map(Object::Real).to_vec();
        updated.insert(Name::from(b"C"), Object::Array(rgb));
    }
    if let Some(flags) = item.style_flags {
        updated.insert(Name::from(b"F"), Object::Integer(flags));
    }
    let write = host.core().object_write(id, Object::Dict(updated));
    commit_writes(host, CommandKind::EditOutlineItem, vec![write]);
}
