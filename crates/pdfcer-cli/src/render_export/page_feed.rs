//! One `export-image` page drawn away from the thread that prints and
//! writes: the work `crate::threads::in_order` runs, and the result the
//! page loop takes back in page order. Nothing here prints or writes.

use pdfcer_emf::{EmfExport, EmfOptions};
use pdfcer_model::document::Document;
use pdfcer_model::page_tree::Page;
use pdfcer_render::export::{ExportError, JpegOptions, Rgb, encode_jpeg, encode_png, flatten_over};
use pdfcer_render::svg::{SvgExport, SvgOptions};
use pdfcer_render::{Diagnostics, RenderError, RenderOptions};

use crate::arg_types::ImageFormatArg;

/// How a rendered page becomes the bytes of a PNG, JPEG or JPEG XL file.
#[derive(Clone, Copy)]
pub(super) struct RasterEncode {
    pub(super) format: ImageFormatArg,
    pub(super) scale: f32,
    pub(super) dpi: f32,
    pub(super) transparent: bool,
    pub(super) background: Option<Rgb>,
    pub(super) quality: u8,
    pub(super) jxl_distance: Option<f32>,
}

impl RasterEncode {
    /// The `background=` token of the result line.
    pub(super) fn background_token(&self) -> String {
        match (self.transparent, self.background) {
            (true, _) => "none".to_owned(),
            (false, Some(bg)) => bg.to_hex(),
            (false, None) => Rgb::WHITE.to_hex(),
        }
    }

    /// Render `page` and encode it.
    pub(super) fn page(
        &self,
        doc: &Document,
        page: &Page,
        render_options: &RenderOptions,
    ) -> Result<RasterPage, RenderError> {
        let rendered = pdfcer_render::render_page_with(doc, page, self.scale, render_options)?;
        let mut max_error_token = String::new();
        let bytes = match self.format {
            ImageFormatArg::Jxl => super::encode_jxl_page(
                &rendered.pixmap,
                self.transparent,
                self.background,
                self.jxl_distance,
                &mut max_error_token,
            ),
            // A non-transparent PNG with a chosen background is flattened
            // here, over that colour; the white default was already
            // composited by the renderer.
            ImageFormatArg::Png => {
                let flat = match self.background {
                    Some(bg) if !self.transparent => flatten_over(&rendered.pixmap, bg),
                    _ => std::borrow::Cow::Borrowed(&rendered.pixmap),
                };
                encode_png(&flat, Some(self.dpi))
            }
            ImageFormatArg::Jpeg => {
                let mut opts = JpegOptions::default();
                opts.quality = self.quality;
                opts.background = self.background.unwrap_or(Rgb::WHITE);
                opts.dpi = Some(self.dpi);
                encode_jpeg(&rendered.pixmap, &opts)
            }
            // The page loop writes these before it reaches the raster route.
            ImageFormatArg::Svg | ImageFormatArg::Emf => Err(ExportError::Encoder {
                format: self.format.as_str(),
                detail: "not a raster format".into(),
            }),
        };
        let (width, height) = (rendered.pixmap.width(), rendered.pixmap.height());
        // The next page of the run paints into this image's memory.
        pdfcer_render::recycle_page_image(rendered.pixmap);
        Ok(RasterPage {
            bytes,
            width,
            height,
            diagnostics: rendered.diagnostics,
            max_error_token,
        })
    }
}

/// What the run draws for each page.
pub(super) enum Route<'a> {
    /// Drawn by the page loop itself: the plate exporter prints as it goes.
    InLoop,
    Emf(&'a EmfOptions),
    Svg(&'a SvgOptions),
    Raster(RasterEncode),
}

/// A rendered and encoded raster page, without its pixels.
pub(super) struct RasterPage {
    pub(super) bytes: Result<Vec<u8>, ExportError>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) diagnostics: Diagnostics,
    /// ` max_error=<n>` for a lossy JPEG XL, otherwise empty.
    pub(super) max_error_token: String,
}

/// One page's result, by route.
pub(super) enum Drawn {
    Emf(Box<Result<EmfExport, RenderError>>),
    Svg(Box<Result<SvgExport, RenderError>>),
    Raster(Box<Result<RasterPage, RenderError>>),
}

/// The pages of one `export-image` run and how each is drawn.
pub(super) struct PageWork<'a> {
    pub(super) doc: &'a Document,
    pub(super) pages: &'a [Page],
    /// 0-based page indices, in output order; job `n` is `selected[n]`.
    pub(super) selected: &'a [usize],
    pub(super) render_options: &'a RenderOptions,
    pub(super) route: Route<'a>,
}

impl PageWork<'_> {
    /// Jobs to feed: one per selected page, none when the loop draws.
    pub(super) fn jobs(&self) -> usize {
        match self.route {
            Route::InLoop => 0,
            _ => self.selected.len(),
        }
    }

    /// Draw job `job`. `None` when there is no such job.
    pub(super) fn draw(&self, job: usize) -> Option<Drawn> {
        let page = self.pages.get(*self.selected.get(job)?)?;
        match &self.route {
            Route::InLoop => None,
            Route::Emf(options) => Some(Drawn::Emf(Box::new(pdfcer_emf::export_emf(
                self.doc,
                page,
                self.render_options,
                options,
            )))),
            Route::Svg(options) => Some(Drawn::Svg(Box::new(pdfcer_render::svg::export_svg(
                self.doc,
                page,
                self.render_options,
                options,
            )))),
            Route::Raster(encode) => Some(Drawn::Raster(Box::new(encode.page(
                self.doc,
                page,
                self.render_options,
            )))),
        }
    }
}

/// The fed EMF result; `otherwise` when the feed carried none.
pub(super) fn emf(
    fed: Option<Option<Drawn>>,
    otherwise: impl FnOnce() -> Result<EmfExport, RenderError>,
) -> Result<EmfExport, RenderError> {
    match fed {
        Some(Some(Drawn::Emf(result))) => *result,
        _ => otherwise(),
    }
}

/// The fed SVG result; `otherwise` when the feed carried none.
pub(super) fn svg(
    fed: Option<Option<Drawn>>,
    otherwise: impl FnOnce() -> Result<SvgExport, RenderError>,
) -> Result<SvgExport, RenderError> {
    match fed {
        Some(Some(Drawn::Svg(result))) => *result,
        _ => otherwise(),
    }
}

/// The fed raster page; `otherwise` when the feed carried none.
pub(super) fn raster(
    fed: Option<Option<Drawn>>,
    otherwise: impl FnOnce() -> Result<RasterPage, RenderError>,
) -> Result<RasterPage, RenderError> {
    match fed {
        Some(Some(Drawn::Raster(result))) => *result,
        _ => otherwise(),
    }
}
