//! White-margin detection: the user-space box around everything a page
//! paints, measured on a render, for "remove white margins" crops.
//!
//! The box is **inferred** (project rule 4): a shell applying it must say
//! so, off-canvas, and should state the limits listed on
//! [`white_margin_crop`].

use pdfcer_model::page_tree::Page;

use crate::{DocumentView, RenderError, RenderOptions, render_page_with_view};

pub use pdfcer_visual_diff::{WHITE_MARGIN_SCALE, WHITE_MARGIN_THRESHOLD, WhiteMarginCrop};

/// Why [`white_margin_crop`] could not answer.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WhiteMarginError {
    /// The margin was negative, NaN or infinite.
    #[error("margin {0} must be zero or more points")]
    BadMargin(f64),
    /// The page failed to render.
    #[error("render failed: {0}")]
    Render(#[from] RenderError),
}

/// Fit a crop to what `page` paints, grown by `margin_pt` points.
///
/// Renders the page's visible region (its crop box) at
/// [`WHITE_MARGIN_SCALE`] with default [`RenderOptions`], so annotation
/// appearances count as content. Returns `Ok(None)` for a page that paints
/// nothing but paper; a shell should leave that page's box alone and say how
/// many pages were blank.
///
/// Limits a shell should disclose:
/// - the box is accurate to one render pixel (half a point);
/// - a near-white background darker than [`WHITE_MARGIN_THRESHOLD`] (a
///   grey scan, a tinted page) counts as content, so such a page may not
///   shrink at all;
/// - only the current crop box is searched, so the result never grows the
///   visible region.
///
/// # Errors
///
/// [`WhiteMarginError::BadMargin`] for a negative or non-finite margin;
/// [`WhiteMarginError::Render`] when the page does not render.
///
/// # Example
///
/// ```no_run
/// # fn run(view: &pdfcer_render::DocumentView<'_>, page: &pdfcer_model::page_tree::Page)
/// # -> Result<(), pdfcer_render::WhiteMarginError> {
/// match pdfcer_render::white_margin_crop(view, page, 6.0)? {
///     Some(found) => println!("crop to {:?}", found.crop),
///     None => println!("blank page; left uncropped"),
/// }
/// # Ok(()) }
/// ```
pub fn white_margin_crop(
    view: &DocumentView<'_>,
    page: &Page,
    margin_pt: f64,
) -> Result<Option<WhiteMarginCrop>, WhiteMarginError> {
    if !margin_pt.is_finite() || margin_pt < 0.0 {
        return Err(WhiteMarginError::BadMargin(margin_pt));
    }
    let rendered =
        render_page_with_view(view, page, WHITE_MARGIN_SCALE, &RenderOptions::default())?;
    Ok(pdfcer_visual_diff::margin_crop(
        &crate::visual_diff::view(&rendered.pixmap),
        page.crop_box,
        page.rotate,
        margin_pt,
    ))
}
