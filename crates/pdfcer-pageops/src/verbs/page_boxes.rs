//! Crop, bleed, trim and art boxes with a rectangle per page (Table 30).

use pdfcer_forms::annot_author::rect_array;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::boxes::{CropCase, crop_box_update, page_dict, slot_and_page};
use super::{PageEditError, base_own_entry, check_certification, check_permission, commit_writes};
use crate::page_box::{PageBox, PageBoxChange, PageBoxEdit};
use crate::page_change::{CropBoxEdit, CropBoxEntry};

/// `PageOpsMut::set_page_boxes`.
pub fn set_page_boxes<H: SessionHost + ?Sized>(
    host: &mut H,
    edits: &[PageBoxEdit],
) -> Result<Vec<PageBoxChange>, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::ModifyContents)?;
    check_certification(core)?;
    let order = sorted_unique(edits)?;
    let slots = page_tree::page_slots(core)?;
    let pages = page_tree::pages_in(core)?;
    let mut changes = Vec::with_capacity(order.len());
    let mut writes: Vec<ObjectWrite> = Vec::new();
    for group in order.chunk_by(|a, b| a.page_index == b.page_index) {
        writes.extend(page_box_group(core, group, &slots, &pages, &mut changes)?);
    }
    if !writes.is_empty() {
        let count = writes.len();
        commit_writes(host, CommandKind::SetPageBoxes { count }, writes);
    }
    Ok(changes)
}

/// Apply one page's edits, pushing a [`PageBoxChange`] per edit; the
/// page's write, if anything changed.
fn page_box_group(
    core: &SessionCore,
    group: &[PageBoxEdit],
    slots: &[page_tree::PageSlot],
    pages: &[page_tree::Page],
    changes: &mut Vec<PageBoxChange>,
) -> Result<Option<ObjectWrite>, PageEditError> {
    let Some(index) = group.first().map(|e| e.page_index) else {
        return Ok(None);
    };
    let (slot, page) = slot_and_page(slots, pages, index)?;
    let id = slot.id;
    let current = page_dict(core, id, "CropBox")?;
    let mut updated = current.clone();
    let media = page.media_box;
    let mut crop = page.crop_box;
    for e in group {
        let change = if e.target == PageBox::Crop {
            let case = CropCase {
                index,
                slot,
                current,
                media_before: media,
                media_after: media,
            };
            let c = crop_box_update(core, &case, &mut updated, e.edit)?;
            crop = c.after;
            PageBoxChange::from_crop(c)
        } else {
            let defaults = (page.crop_box, crop);
            print_box_update(core, *e, id, &mut updated, media, defaults)?
        };
        changes.push(change);
    }
    Ok((&updated != current).then(|| core.dict_write(id, updated)))
}

/// Apply a bleed, trim or art edit to `updated`. `defaults` is the
/// effective crop box before and after this call.
fn print_box_update(
    core: &SessionCore,
    e: PageBoxEdit,
    id: ObjId,
    updated: &mut Dict,
    media: Rect,
    defaults: (Rect, Rect),
) -> Result<PageBoxChange, PageEditError> {
    let key = e.target.key();
    let parse = |value: &Object| page_tree::parse_rect(core, value, key).ok();
    let effective = |own: Option<Rect>, default: Rect| {
        own.and_then(|r| media.intersection(&r)).unwrap_or(default)
    };
    let before = effective(updated.get(key.as_bytes()).and_then(parse), defaults.0);
    let (entry, after, overhangs) = match e.edit {
        CropBoxEdit::Reset => {
            updated.remove(key.as_bytes());
            (CropBoxEntry::Absent, defaults.1, false)
        }
        CropBoxEdit::Set(rect) => {
            let rect = Rect::from_corners(rect.llx, rect.lly, rect.urx, rect.ury);
            let finite = [rect.llx, rect.lly, rect.urx, rect.ury]
                .iter()
                .all(|v| v.is_finite());
            let Some(after) = media.intersection(&rect).filter(|_| finite) else {
                return Err(PageEditError::PageBoxEmpty {
                    page_index: e.page_index,
                    target: e.target,
                });
            };
            let base_own = base_own_entry(core, id, key.as_bytes());
            let entry = match base_own {
                Some(original) if parse(original) == Some(rect) => {
                    updated.insert(Name::from(key.as_bytes()), original.clone());
                    CropBoxEntry::BaseSpellingKept
                }
                _ => {
                    updated.insert(Name::from(key.as_bytes()), rect_array(rect));
                    CropBoxEntry::ExplicitWritten
                }
            };
            (entry, after, !media.contains(&rect))
        }
    };
    Ok(PageBoxChange {
        page_index: e.page_index,
        target: e.target,
        before,
        after,
        entry,
        overhangs_media_box: overhangs,
    })
}

/// `edits` in page-then-box order, refusing two edits to one page's box.
fn sorted_unique(edits: &[PageBoxEdit]) -> Result<Vec<PageBoxEdit>, PageEditError> {
    let mut order: Vec<PageBoxEdit> = edits.to_vec();
    order.sort_by_key(|e| (e.page_index, e.target));
    if let Some((a, _)) = order
        .iter()
        .zip(order.iter().skip(1))
        .find(|(a, b)| (a.page_index, a.target) == (b.page_index, b.target))
    {
        return Err(PageEditError::PageBoxRepeated {
            page_index: a.page_index,
            target: a.target,
        });
    }
    Ok(order)
}
