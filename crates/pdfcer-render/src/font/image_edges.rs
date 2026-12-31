//! How the edges of an axis-aligned image meet the pixel grid.

/// How the edges of an image placed axis-aligned on the device grid
/// (upright or a quarter turn) are rasterised, for sampled images and
/// stencil masks alike.
///
/// §10.6.4 paints every pixel a shape touches in a bilevel model and is
/// silent on antialiasing. An image's edge is a sampling boundary rather
/// than an outline, so readers differ: most snap it to the pixel grid, so
/// thousands of abutting sub-pixel images tile solidly, where an
/// antialiased edge conflates (each image's partial coverage composites
/// over the last and the run washes out). A rotated or skewed image is
/// antialiased under either mode, as [`EdgeAntialiasing`] says.
///
/// [`EdgeAntialiasing`]: super::EdgeAntialiasing
///
/// # Example
///
/// ```
/// use pdfcer_render::{ImageEdges, RenderOptions};
///
/// assert_eq!(RenderOptions::default().image_edges, ImageEdges::Snapped);
/// let smooth = RenderOptions::default().with_image_edges(ImageEdges::Antialiased);
/// assert_eq!(smooth.image_edges, ImageEdges::Antialiased);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ImageEdges {
    /// Each edge is rounded to the nearest pixel boundary and drawn without
    /// antialiasing; an image thinner than a pixel in either axis covers
    /// the one pixel its centre lies in, so it can neither vanish nor
    /// fade. The default, as the majority of reference readers draw it.
    #[default]
    Snapped,
    /// An image at least one pixel wide and tall is drawn with hard edges
    /// at pixel centres; a thinner one keeps antialiased edges, so it
    /// renders as a faint smear of its true coverage.
    Antialiased,
}

impl super::RenderOptions {
    /// Set how axis-aligned image edges meet the pixel grid, returning
    /// `self` for chaining. See [`ImageEdges`].
    #[must_use]
    pub const fn with_image_edges(mut self, mode: ImageEdges) -> Self {
        self.image_edges = mode;
        self
    }
}
