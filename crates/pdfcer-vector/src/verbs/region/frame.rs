//! Step 5, and the final annotation strip: frame the copied page to the
//! region.
//!
//! §14.11.2: a reader intersects every page box with the media box, so a
//! `/TrimBox`, `/BleedBox` or `/ArtBox` reaching past the new media box is
//! clamped to it here rather than left for each reader to clamp.

use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_model::writer::{DirtySet, SaveOptions, save_full};

use super::{FrameTally, StepError};

/// Page entries that describe the page outside the region or act on it:
/// `/Annots` (everything left after flattening), `/Thumb` (a picture of the
/// whole page), `/B` (article beads) and `/AA` (page actions).
const DROPPED: [&[u8]; 4] = [b"Annots", b"Thumb", b"B", b"AA"];

/// Set the boxes and drop [`DROPPED`] on the copied page.
pub fn frame(doc: &Document, rect: Rect) -> Result<(Vec<u8>, FrameTally), StepError> {
    let mut report = FrameTally::default();
    let (id, mut page) = first_page(doc)?;
    report.annotations_removed = page
        .get(b"Annots")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_array)
        .map_or(0, <[Object]>::len);
    for key in DROPPED {
        page.remove(key);
    }
    for key in [&b"TrimBox"[..], b"BleedBox", b"ArtBox"] {
        let Some(value) = page.get(key) else {
            continue;
        };
        let current = page_tree::parse_rect(doc, value, "box").ok();
        match current.and_then(|r| r.intersection(&rect)) {
            Some(clamped) if Some(clamped) == current => {}
            Some(clamped) => {
                page.insert(Name::from(key), rect_object(clamped));
                report.boxes_clamped = report.boxes_clamped.saturating_add(1);
            }
            None => {
                page.remove(key);
                report.boxes_clamped = report.boxes_clamped.saturating_add(1);
            }
        }
    }
    page.insert(Name::from(b"MediaBox"), rect_object(rect));
    page.insert(Name::from(b"CropBox"), rect_object(rect));
    Ok((save_page(doc, id, page)?, report))
}

/// Remove whatever `/Annots` survived redaction (its own marks included).
pub fn strip_annots(doc: Document) -> Result<Vec<u8>, StepError> {
    let (id, mut page) = first_page(&doc)?;
    if page.remove(b"Annots").is_none() {
        return Ok(doc.bytes().to_vec());
    }
    save_page(&doc, id, page)
}

fn first_page(doc: &Document) -> Result<(ObjId, Dict), StepError> {
    let pages = page_tree::pages(doc).map_err(StepError::from)?;
    let page = pages.first().ok_or(StepError::NoPages)?;
    let dict = doc
        .value(page.id)
        .and_then(Object::as_dict)
        .cloned()
        .ok_or(StepError::NoPages)?;
    Ok((page.id, dict))
}

fn save_page(doc: &Document, id: ObjId, page: Dict) -> Result<Vec<u8>, StepError> {
    // bypass-exempt: writes a scratch revision of a one-page copy that only
    // `extract_region` reads; no editing session or operator file is involved.
    let mut dirty = DirtySet::empty();
    dirty.replace(id, Object::Dict(page));
    // bypass-exempt: as above.
    Ok(save_full(doc, &dirty, &SaveOptions::identity())?.0)
}

fn rect_object(r: Rect) -> Object {
    Object::Array(
        [r.llx, r.lly, r.urx, r.ury]
            .into_iter()
            .map(|v| {
                if v.fract() == 0.0 && v.abs() < 1e15 {
                    #[allow(clippy::cast_possible_truncation)] // integral and in range
                    Object::Integer(v as i64)
                } else {
                    Object::Real(v)
                }
            })
            .collect(),
    )
}
