//! Page matching for the visual comparison: render a page small and reduce
//! it to a signature; the signature, similarity and alignment are
//! `pdfcer-visual-diff`'s.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::Page;
pub(crate) use pdfcer_visual_diff::{Pairing, Signature, align};

use crate::{RenderError, RenderOptions, render_page_with};

/// Render `page` small and reduce it to a [`Signature`].
pub(crate) fn signature(
    doc: &Document,
    page: &Page,
    render: &RenderOptions,
) -> Result<Signature, RenderError> {
    let crop = page.crop_box;
    let long = (crop.urx - crop.llx).abs().max((crop.ury - crop.lly).abs());
    #[allow(clippy::cast_possible_truncation)] // a page side in points fits f32
    let scale = if long > 0.0 {
        pdfcer_visual_diff::SIGNATURE_THUMB / long as f32
    } else {
        1.0
    };
    let r = render_page_with(doc, page, scale, render)?;
    Ok(Signature::from_pixels(&crate::visual_diff::view(&r.pixmap)))
}
