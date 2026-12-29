//! Before/after visual comparison of two versions of a document: each page
//! rendered at the same scale and options, scored by SSIM and by how many
//! pixels moved past a threshold. Built for the optimize report (what did
//! the size reduction cost on screen?) and usable for any two revisions
//! with the same page count.

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::PageTreeError;
use pdfcer_model::source::ObjectSource;
use pdfcer_visual_diff::{PixelView, SizeChanged};
use tiny_skia::Pixmap;

pub use pdfcer_visual_diff::{ChangedRegion, PageDiff};

use crate::{RenderError, RenderOptions, RenderedPage, render_page_with};

/// How [`visual_diff`] renders and what counts as a changed pixel.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct VisualDiffOptions {
    /// Device pixels per user-space unit (`dpi / 72`). Default `1.0`.
    pub scale: f32,
    /// A pixel is changed when any of R, G, B moved by more than this
    /// (0-255). Default 8, above re-encode and antialiasing noise.
    pub threshold: u8,
    /// Options for both renders. Default: [`RenderOptions::default`].
    pub render: RenderOptions,
    /// Threads the pages are rendered on, as [`crate::parallel::in_order`]
    /// reads it: `1` (the default) is serial, `0` every core. The result is
    /// the same at every value.
    pub threads: usize,
}

impl Default for VisualDiffOptions {
    fn default() -> Self {
        Self {
            scale: 1.0,
            threshold: 8,
            render: RenderOptions::default(),
            threads: 1,
        }
    }
}

impl VisualDiffOptions {
    /// Render at `scale` device pixels per point.
    #[must_use]
    pub fn with_scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Count a pixel changed past `threshold` levels.
    #[must_use]
    pub fn with_threshold(mut self, threshold: u8) -> Self {
        self.threshold = threshold;
        self
    }

    /// Set [`Self::threads`].
    #[must_use]
    pub fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }
}

/// Why a page could not be compared.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum VisualDiffError {
    /// The page exists in only one of the two documents.
    #[error("the page is missing from the {side} document")]
    MissingPage {
        /// `"before"` or `"after"`.
        side: &'static str,
    },
    /// One of the renders failed.
    #[error("the {side} render failed: {source}")]
    Render {
        /// `"before"` or `"after"`.
        side: &'static str,
        /// The render failure.
        #[source]
        source: RenderError,
    },
    /// The two renders have different pixel sizes: the page's box changed.
    #[error("the page size changed from {before:?} to {after:?} pixels")]
    SizeChanged {
        /// Before, (width, height).
        before: (u32, u32),
        /// After, (width, height).
        after: (u32, u32),
    },
}

/// Compare every page of `before` with the same page of `after`.
///
/// One entry per page of the longer document, in page order; a page only
/// one side has is [`VisualDiffError::MissingPage`].
///
/// # Errors
///
/// [`PageTreeError`] when either page tree cannot be read.
pub fn visual_diff(
    before: &Document,
    after: &Document,
    options: &VisualDiffOptions,
) -> Result<Vec<Result<PageDiff, VisualDiffError>>, PageTreeError> {
    let (a, b) = (before.page_list()?, after.page_list()?);
    let render = |doc: &Document, page, side| {
        render_page_with(doc, page, options.scale, &options.render)
            .map_err(|source| VisualDiffError::Render { side, source })
    };
    let one = |i: usize| {
        let pa = a
            .get(i)
            .ok_or(VisualDiffError::MissingPage { side: "before" })?;
        let pb = b
            .get(i)
            .ok_or(VisualDiffError::MissingPage { side: "after" })?;
        diff_rendered(
            &render(before, pa, "before")?,
            &render(after, pb, "after")?,
            options.threshold,
        )
    };
    Ok(crate::parallel::in_order(
        options.threads,
        a.len().max(b.len()),
        one,
        |pages| pages.collect(),
    ))
}

/// Compare two renders of the same page.
///
/// # Errors
///
/// [`VisualDiffError::SizeChanged`] when the pixel sizes differ.
pub fn diff_rendered(
    before: &RenderedPage,
    after: &RenderedPage,
    threshold: u8,
) -> Result<PageDiff, VisualDiffError> {
    pdfcer_visual_diff::diff_pixels(&view(&before.pixmap), &view(&after.pixmap), threshold)
        .map_err(Into::into)
}

/// A picture of where two renders differ: the after render washed out to
/// light grey, with every pixel past `threshold` painted red, more opaque
/// the larger the change.
///
/// # Errors
///
/// [`VisualDiffError::SizeChanged`] when the pixel sizes differ.
pub fn diff_heatmap(
    before: &RenderedPage,
    after: &RenderedPage,
    threshold: u8,
) -> Result<Pixmap, VisualDiffError> {
    let rgba = pdfcer_visual_diff::diff_heatmap_rgba(
        &view(&before.pixmap),
        &view(&after.pixmap),
        threshold,
    )?;
    let mut out = after.pixmap.clone();
    out.data_mut().copy_from_slice(&rgba);
    Ok(out)
}

impl From<SizeChanged> for VisualDiffError {
    fn from(e: SizeChanged) -> Self {
        Self::SizeChanged {
            before: e.before,
            after: e.after,
        }
    }
}

/// A [`Pixmap`]'s pixels as a comparison view.
pub(crate) fn view(p: &Pixmap) -> PixelView<'_> {
    PixelView::rgba8(p.width(), p.height(), p.data()).unwrap_or_else(|_| PixelView::empty())
}
