//! Step 6: mark the four bands around the region for redaction.

use pdfcer_fonts::vartext::Quadding;
use pdfcer_forms::annot_author::{Quad, RedactSpec};
use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_pageops::PageOpError;
use pdfcer_redact::offpage::{BAND_MARGIN, grow_to_drawn, scan_page};
use pdfcer_redact::outside::soft_mask_reach;

use super::{RegionError, RegionHost};

/// Mark everything outside `rect` for redaction, out to the union of the
/// region, the page's media box, every object the page draws and every
/// soft-mask group's area.
pub(super) fn mark_bands<H: RegionHost>(doc: Document, rect: Rect) -> Result<Vec<u8>, RegionError> {
    let pages = page_tree::pages(&doc).map_err(PageOpError::from)?;
    let page = pages.first().ok_or(PageOpError::NoPages)?;
    let scan = scan_page(&doc.view(), page, 0, 0.0)?;
    let outer = Rect {
        llx: rect.llx.min(page.media_box.llx),
        lly: rect.lly.min(page.media_box.lly),
        urx: rect.urx.max(page.media_box.urx),
        ury: rect.ury.max(page.media_box.ury),
    };
    let outer = grow_to_drawn(outer, &scan.drawn);
    // The scan does not see inside soft-mask groups; cover what they paint.
    let outer = soft_mask_reach(&doc, page).map_or(outer, |m| Rect {
        llx: outer.llx.min(m.llx),
        lly: outer.lly.min(m.lly),
        urx: outer.urx.max(m.urx),
        ury: outer.ury.max(m.ury),
    });
    let mut session = H::open(doc);
    for band in bands(rect, outer) {
        let spec = RedactSpec {
            quads: vec![Quad::from_rect(band)],
            // No `/IC`: Table 192 leaves the region transparent on apply, so
            // the bands paint nothing.
            fill: None,
            overlay_text: None,
            quadding: Quadding::Left,
        };
        session.add_first_page_redaction(&spec)?;
    }
    Ok(session.to_identity_bytes()?)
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
