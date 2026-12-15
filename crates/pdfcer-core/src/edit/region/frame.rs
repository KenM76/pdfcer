//! Step 6: mark the four bands around the region for redaction.

use crate::annot_author::{Quad, RedactSpec};
use crate::document::Document;
use crate::edit::EditSession;
use crate::offpage::{BAND_MARGIN, scan_page};
use crate::page_tree::{self, Rect};
use crate::vartext::Quadding;
use crate::writer::SaveOptions;

use super::RegionError;
use crate::pageops::PageOpError;

/// Mark everything outside `rect` for redaction, out to the union of the
/// region, the page's media box and every object the page draws.
pub(super) fn mark_bands(doc: Document, rect: Rect) -> Result<Vec<u8>, RegionError> {
    let pages = page_tree::pages(&doc).map_err(PageOpError::from)?;
    let page = pages.first().ok_or(PageOpError::NoPages)?;
    let scan = scan_page(&doc.view(), page, 0, 0.0)?;
    let mut outer = Rect {
        llx: rect.llx.min(page.media_box.llx),
        lly: rect.lly.min(page.media_box.lly),
        urx: rect.urx.max(page.media_box.urx),
        ury: rect.ury.max(page.media_box.ury),
    };
    let d = scan.drawn;
    if [d.min.x, d.min.y, d.max.x, d.max.y]
        .iter()
        .all(|v| v.is_finite())
    {
        outer.llx = outer.llx.min(d.min.x);
        outer.lly = outer.lly.min(d.min.y);
        outer.urx = outer.urx.max(d.max.x);
        outer.ury = outer.ury.max(d.max.y);
    }
    let mut session = EditSession::new(doc);
    for band in bands(rect, outer) {
        let spec = RedactSpec {
            quads: vec![Quad::from_rect(band)],
            // No `/IC`: Table 192 leaves the region transparent on apply, so
            // the bands paint nothing.
            fill: None,
            overlay_text: None,
            quadding: Quadding::Left,
        };
        session.redaction_mut().add_redaction(0, &spec)?;
    }
    Ok(session.to_full_bytes(&SaveOptions::identity())?.0)
}

/// The four non-overlapping bands between `rect` and `outer` grown by
/// [`BAND_MARGIN`]: full-width above and below, region-height left and
/// right.
fn bands(rect: Rect, outer: Rect) -> Vec<Rect> {
    let (x0, y0) = (outer.llx - BAND_MARGIN, outer.lly - BAND_MARGIN);
    let (x1, y1) = (outer.urx + BAND_MARGIN, outer.ury + BAND_MARGIN);
    [
        Rect::from_corners(x0, rect.ury, x1, y1),
        Rect::from_corners(x0, y0, x1, rect.lly),
        Rect::from_corners(x0, rect.lly, rect.llx, rect.ury),
        Rect::from_corners(rect.urx, rect.lly, x1, rect.ury),
    ]
    .into_iter()
    .filter(|b| b.width() > 0.0 && b.height() > 0.0)
    .collect()
}
