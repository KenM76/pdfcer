//! Media and crop boxes, and resizing both together (§14.11.2, Table 30).

use pdfcer_forms::annot_author::rect_array;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Page, PageSlot, Rect};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{
    PageEditError, base_own_entry, check_certification, check_permission, commit_writes,
    distinct_sorted,
};
use crate::page_change::{
    CropBoxChange, CropBoxEdit, CropBoxEntry, CropFollow, MediaBoxChange, MediaBoxEntry,
    PageResize, PageSizeAdvisory,
};

/// `PageOpsMut::set_media_box`.
pub fn set_media_box<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    rect: Rect,
) -> Result<MediaBoxChange, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::ModifyContents)?;
    check_certification(core)?;
    let target = normalize_media_box(rect)?;
    let slots = page_tree::page_slots(core)?;
    let (change, write) = media_box_write(core, page_index, target, &slots)?;
    if let Some(write) = write {
        commit_writes(host, CommandKind::SetMediaBox { page_index }, vec![write]);
    }
    Ok(change)
}

/// `PageOpsMut::set_media_boxes`.
pub fn set_media_boxes<H: SessionHost + ?Sized>(
    host: &mut H,
    indices: &[usize],
    rect: Rect,
) -> Result<Vec<MediaBoxChange>, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::ModifyContents)?;
    check_certification(core)?;
    let target = normalize_media_box(rect)?;

    // One `slots` snapshot serves every page: these writes rewrite leaf
    // pages only, never the tree's shape.
    let slots = page_tree::page_slots(core)?;
    let mut changes = Vec::new();
    let mut writes: Vec<ObjectWrite> = Vec::new();
    for index in distinct_sorted(indices) {
        let (change, write) = media_box_write(core, index, target, &slots)?;
        changes.push(change);
        writes.extend(write);
    }
    if !writes.is_empty() {
        let count = writes.len();
        commit_writes(host, CommandKind::SetMediaBoxes { count }, writes);
    }
    Ok(changes)
}

/// `PageOpsMut::set_crop_boxes`.
pub fn set_crop_boxes<H: SessionHost + ?Sized>(
    host: &mut H,
    indices: &[usize],
    edit: CropBoxEdit,
) -> Result<Vec<CropBoxChange>, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::ModifyContents)?;
    check_certification(core)?;
    let slots = page_tree::page_slots(core)?;
    let pages = page_tree::pages_in(core)?;
    let mut changes = Vec::new();
    let mut writes: Vec<ObjectWrite> = Vec::new();
    for index in distinct_sorted(indices) {
        let (slot, page) = slot_and_page(&slots, &pages, index)?;
        let current = page_dict(core, slot.id, "CropBox")?;
        let mut updated = current.clone();
        let case = CropCase {
            index,
            slot,
            current,
            media_before: page.media_box,
            media_after: page.media_box,
        };
        changes.push(crop_box_update(core, &case, &mut updated, edit)?);
        if &updated != current {
            writes.push(core.dict_write(slot.id, updated));
        }
    }
    if !writes.is_empty() {
        let count = writes.len();
        commit_writes(host, CommandKind::SetCropBoxes { count }, writes);
    }
    Ok(changes)
}

/// `PageOpsMut::resize_pages`.
pub fn resize_pages<H: SessionHost + ?Sized>(
    host: &mut H,
    indices: &[usize],
    rect: Rect,
    follow: CropFollow,
) -> Result<Vec<PageResize>, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::ModifyContents)?;
    check_certification(core)?;
    let target = normalize_media_box(rect)?;
    let slots = page_tree::page_slots(core)?;
    let pages = page_tree::pages_in(core)?;
    let mut results = Vec::new();
    let mut writes: Vec<ObjectWrite> = Vec::new();
    for index in distinct_sorted(indices) {
        let (mut media, write) = media_box_write(core, index, target, &slots)?;
        let (slot, page) = slot_and_page(&slots, &pages, index)?;
        let current = page_dict(core, slot.id, "CropBox")?;
        let mut updated = match write.and_then(|w| w.after) {
            Some(Object::Dict(d)) => d,
            _ => current.clone(),
        };
        let crop = if crop_follows_resize(page, follow) {
            let case = CropCase {
                index,
                slot,
                current,
                media_before: page.media_box,
                media_after: target,
            };
            let change = crop_box_update(core, &case, &mut updated, CropBoxEdit::Set(target))?;
            media.crop_box_outside = None;
            Some(change)
        } else {
            None
        };
        results.push(PageResize { media, crop });
        if &updated != current {
            writes.push(core.dict_write(slot.id, updated));
        }
    }
    if !writes.is_empty() {
        let count = writes.len();
        commit_writes(host, CommandKind::ResizePages { count }, writes);
    }
    Ok(results)
}

/// Page `index`'s tree slot and resolved page.
pub(super) fn slot_and_page<'a>(
    slots: &'a [PageSlot],
    pages: &'a [Page],
    index: usize,
) -> Result<(&'a PageSlot, &'a Page), PageEditError> {
    slots
        .get(index)
        .zip(pages.get(index))
        .ok_or(PageEditError::PageOutOfRange {
            index,
            count: slots.len(),
        })
}

/// The page dictionary `id`; `key` names the entry being edited.
pub(super) fn page_dict<'a>(
    core: &'a SessionCore,
    id: ObjId,
    key: &'static str,
) -> Result<&'a Dict, PageEditError> {
    match core.value(id) {
        Some(Object::Dict(d)) => Ok(d),
        _ => Err(PageEditError::NotADictionary { id, key }),
    }
}

/// `rect` with its corners in order (§7.9.5 lets a caller give either
/// diagonal), refusing one with no area or a non-finite side.
pub(super) fn normalize_media_box(rect: Rect) -> Result<Rect, PageEditError> {
    let target = Rect::from_corners(rect.llx, rect.lly, rect.urx, rect.ury);
    let (w, h) = (target.width(), target.height());
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return Err(PageEditError::MediaBoxDegenerate { w, h });
    }
    Ok(target)
}

/// Whether a page's own `/CropBox` moves with a resize under `follow`.
fn crop_follows_resize(page: &Page, follow: CropFollow) -> bool {
    page.crop_box_resolution != page_tree::BoxResolution::Defaulted
        && match follow {
            CropFollow::Keep => false,
            CropFollow::Always => true,
            CropFollow::WhenItMatched => page.crop_box == page.media_box,
        }
}

/// The object write (if any) that sets `page_index`'s media box to
/// `target` (normalized), and what it changes.
fn media_box_write(
    core: &SessionCore,
    page_index: usize,
    target: Rect,
    slots: &[PageSlot],
) -> Result<(MediaBoxChange, Option<ObjectWrite>), PageEditError> {
    let count = slots.len();
    let slot = slots.get(page_index).ok_or(PageEditError::PageOutOfRange {
        index: page_index,
        count,
    })?;
    let id = slot.id;
    let parse = |value: &Object, key| page_tree::parse_rect(core, value, key).ok();

    // From the CURRENT tree, so a page a reorder moved is judged against
    // its new ancestry.
    let inherited = slot
        .inherited
        .media_box
        .as_ref()
        .and_then(|value| parse(value, "MediaBox"));
    let current = page_dict(core, id, "MediaBox")?;

    // `None` only on a page with neither, which §7.7.3.4 forbids but files
    // do; this verb repairs it.
    let before = current
        .get(b"MediaBox")
        .and_then(|value| parse(value, "MediaBox"))
        .or(inherited);
    // Absent, the crop box defaults to the media box (Table 30) and follows
    // the new size, so there is nothing to disclose.
    let crop_box = current
        .get(b"CropBox")
        .or(slot.inherited.crop_box.as_ref())
        .and_then(|value| parse(value, "CropBox"));
    // Bleed, trim and art boxes are not inheritable (Table 30).
    let own_box_outside = |key: &'static str| {
        current
            .get(key.as_bytes())
            .and_then(|value| parse(value, key))
            .filter(|r| !target.contains(r))
    };

    let mut updated = current.clone();
    let entry = write_media_box(core, id, &mut updated, target, inherited);
    let change = MediaBoxChange {
        page_index,
        before,
        after: target,
        inherited,
        entry,
        crop_box_outside: crop_box.filter(|c| !target.contains(c)),
        bleed_box_outside: own_box_outside("BleedBox"),
        trim_box_outside: own_box_outside("TrimBox"),
        art_box_outside: own_box_outside("ArtBox"),
        lost_area: before.is_some_and(|b| !target.contains(&b)),
        size_advisory: PageSizeAdvisory::for_rect(target),
    };
    let write = (&updated != current).then(|| core.dict_write(id, updated));
    Ok((change, write))
}

/// Put `target` in `page` as its `/MediaBox`: the base file's own spelling
/// when it denotes `target`, no entry when the page would inherit it, else
/// an explicit one.
fn write_media_box(
    core: &SessionCore,
    id: ObjId,
    page: &mut Dict,
    target: Rect,
    inherited: Option<Rect>,
) -> MediaBoxEntry {
    let base_own = base_own_entry(core, id, b"MediaBox")
        .filter(|v| page_tree::parse_rect(core, v, "MediaBox").is_ok_and(|r| r == target));
    if let Some(original) = base_own {
        page.insert(Name::from(b"MediaBox"), original.clone());
        MediaBoxEntry::BaseSpellingKept
    } else if inherited == Some(target) {
        page.remove(b"MediaBox");
        MediaBoxEntry::InheritedSoOwnEntryRemoved
    } else {
        page.insert(Name::from(b"MediaBox"), rect_array(target));
        MediaBoxEntry::ExplicitWritten
    }
}

/// The page a crop-box edit is judged against.
pub(super) struct CropCase<'a> {
    /// The 0-based page index.
    pub(super) index: usize,
    /// The page's place in the tree.
    pub(super) slot: &'a PageSlot,
    /// The page's dictionary before the operation.
    pub(super) current: &'a Dict,
    /// Its media box then.
    pub(super) media_before: Rect,
    /// The media box the result is judged against.
    pub(super) media_after: Rect,
}

/// Apply `edit` to `updated` (a copy of the page's dictionary, possibly
/// already carrying a new `/MediaBox`) and report the change.
pub(super) fn crop_box_update(
    core: &SessionCore,
    case: &CropCase<'_>,
    updated: &mut Dict,
    edit: CropBoxEdit,
) -> Result<CropBoxChange, PageEditError> {
    let &CropCase {
        index,
        slot,
        current,
        media_before,
        media_after,
    } = case;
    let parse = |value: &Object| page_tree::parse_rect(core, value, "CropBox").ok();
    let inherited = slot.inherited.crop_box.as_ref().and_then(parse);
    let written_before = current.get(b"CropBox").and_then(parse).or(inherited);
    let before = written_before
        .and_then(|c| media_before.intersection(&c))
        .unwrap_or(media_before);

    // The rectangle the page should show, as written, and whether an
    // ancestor's crop box may stand for it.
    let (wanted, overhangs) = match edit {
        CropBoxEdit::Reset => (media_after, false),
        CropBoxEdit::Set(rect) => {
            let rect = page_tree::Rect::from_corners(rect.llx, rect.lly, rect.urx, rect.ury);
            let finite = [rect.llx, rect.lly, rect.urx, rect.ury]
                .iter()
                .all(|v| v.is_finite());
            if !finite || media_after.intersection(&rect).is_none() {
                return Err(PageEditError::CropBoxEmpty { page_index: index });
            }
            (rect, !media_after.contains(&rect))
        }
    };

    let base_own = base_own_entry(core, slot.id, b"CropBox");
    let base_means_wanted = base_own.and_then(parse) == Some(wanted);
    // What the page shows with no own entry: the inherited crop box
    // clipped to the sheet, or the sheet itself.
    let shown_without_own = inherited
        .and_then(|c| media_after.intersection(&c))
        .unwrap_or(media_after);

    let entry = match (edit, base_own) {
        (_, Some(original)) if base_means_wanted => {
            updated.insert(Name::from(b"CropBox"), original.clone());
            CropBoxEntry::BaseSpellingKept
        }
        (CropBoxEdit::Reset, _) if shown_without_own == media_after => {
            updated.remove(b"CropBox");
            if inherited.is_some() {
                CropBoxEntry::InheritedSoOwnEntryRemoved
            } else {
                CropBoxEntry::Absent
            }
        }
        _ if inherited == Some(wanted) => {
            updated.remove(b"CropBox");
            CropBoxEntry::InheritedSoOwnEntryRemoved
        }
        _ => {
            updated.insert(Name::from(b"CropBox"), rect_array(wanted));
            CropBoxEntry::ExplicitWritten
        }
    };
    let after = media_after.intersection(&wanted).unwrap_or(media_after);
    Ok(CropBoxChange {
        page_index: index,
        before,
        after,
        entry,
        overhangs_media_box: overhangs,
    })
}
