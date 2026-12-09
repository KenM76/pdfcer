//! Page rotation (`/Rotate`, Table 30).

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Name, Object};
use pdfcer_model::page_tree;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{
    PageEditError, base_own_entry, check_certification, check_permission, commit_writes,
    distinct_sorted,
};

/// `PageOpsMut::set_page_rotation`.
pub fn set_page_rotation<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    degrees: i32,
) -> Result<(), PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::Assemble)?;
    let Some((write, degrees)) = rotation_write(core, page_index, degrees)? else {
        return Ok(()); // no-op
    };
    let kind = CommandKind::SetPageRotation {
        page_index,
        degrees,
    };
    commit_writes(host, kind, vec![write]);
    Ok(())
}

/// `PageOpsMut::rotate_page_by`.
pub fn rotate_page_by<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    delta: i32,
) -> Result<(), PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::Assemble)?;
    if delta % 90 != 0 {
        return Err(PageEditError::RotationNotMultipleOf90 { degrees: delta });
    }
    let target = turned(&page_tree::pages_in(core)?, page_index, delta)?;
    set_page_rotation(host, page_index, target)
}

/// `PageOpsMut::rotate_pages`.
pub fn rotate_pages<H: SessionHost + ?Sized>(
    host: &mut H,
    indices: &[usize],
    delta: i32,
) -> Result<usize, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::Assemble)?;
    check_certification(core)?;
    if delta % 90 != 0 {
        return Err(PageEditError::RotationNotMultipleOf90 { degrees: delta });
    }
    let pages = page_tree::pages_in(core)?;
    let mut writes: Vec<ObjectWrite> = Vec::new();
    for index in distinct_sorted(indices) {
        let target = turned(&pages, index, delta)?;
        if let Some((write, _)) = rotation_write(core, index, target)? {
            writes.push(write);
        }
    }
    let changed = writes.len();
    if changed == 0 {
        return Ok(0);
    }
    let kind = CommandKind::RotatePages {
        count: changed,
        delta,
    };
    commit_writes(host, kind, writes);
    Ok(changed)
}

/// Page `index`'s current rotation turned by `delta` degrees.
fn turned(pages: &[page_tree::Page], index: usize, delta: i32) -> Result<i32, PageEditError> {
    let current = pages
        .get(index)
        .ok_or(PageEditError::PageOutOfRange {
            index,
            count: pages.len(),
        })?
        .rotate;
    let target = i64::from(current) + i64::from(delta);
    Ok(i32::from(normalize_rotation(target)))
}

/// A `/Rotate` value as `0`/`90`/`180`/`270`: `-90` and `450` both mean a
/// quarter turn, hence the positive modulo, and a malformed non-multiple
/// rounds down to the quarter turn the page-tree walk reads it as.
pub const fn normalize_rotation(degrees: i64) -> u16 {
    let wrapped = degrees.rem_euclid(360);
    ((wrapped / 90) * 90) as u16 // 0..=270, so the cast is exact
}

/// The object write that sets `page_index`'s rotation, and the rotation
/// written; `None` when nothing changes. The base file's own spelling is
/// kept when it means the target, no entry is kept when the page would
/// inherit it, else an explicit one is written: so four quarter turns net
/// to nothing.
fn rotation_write(
    core: &SessionCore,
    page_index: usize,
    degrees: i32,
) -> Result<Option<(ObjectWrite, u16)>, PageEditError> {
    if degrees % 90 != 0 {
        return Err(PageEditError::RotationNotMultipleOf90 { degrees });
    }
    let normalized = normalize_rotation(i64::from(degrees));

    let slots = page_tree::page_slots(core)?;
    let count = slots.len();
    let slot = slots.get(page_index).ok_or(PageEditError::PageOutOfRange {
        index: page_index,
        count,
    })?;
    let id = slot.id;
    // What this page would show with no entry of its own — from the
    // CURRENT tree, so a page moved under a different ancestor by a
    // reorder is judged against its new ancestry.
    let inherited = slot
        .inherited
        .rotate
        .as_ref()
        .map(|value| core.resolve(value).clone())
        .and_then(|value| value.as_int())
        .map_or(0, normalize_rotation);

    let Some(Object::Dict(current)) = core.value(id) else {
        return Err(PageEditError::NotADictionary { id, key: "Rotate" });
    };
    let mut updated = current.clone();

    // Rule 1: the base file's physical entry, if it means the target.
    let base_own = base_own_entry(core, id, b"Rotate");
    let base_own_means_target = base_own
        .and_then(Object::as_int)
        .is_some_and(|v| normalize_rotation(v) == normalized);

    if let (true, Some(original)) = (base_own_means_target, base_own) {
        updated.insert(Name::from(b"Rotate"), original.clone());
    } else if normalized == inherited {
        updated.remove(b"Rotate");
    } else {
        updated.insert(
            Name::from(b"Rotate"),
            Object::Integer(i64::from(normalized)),
        );
    }

    if updated == *current {
        return Ok(None); // no-op — nothing reaches the undo stack
    }
    Ok(Some((core.dict_write(id, updated), normalized)))
}
