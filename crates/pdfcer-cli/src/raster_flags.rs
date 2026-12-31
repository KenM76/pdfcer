//! The rasteriser's speed-for-fidelity and thin-outline flags, shared by
//! `render-page` and `export-image`.

/// `--text-stroke-width`: how an outline drawn round text that is thinner
/// than one pixel is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum TextStrokeWidthArg {
    /// The outline is drawn as thin as the file says, so a faint outline
    /// adds faint ink.
    #[default]
    TrueWidth,
    /// The outline is drawn at least one pixel wide, like a thin line.
    OnePixelFloor,
}

/// `--image-edges`: whether the edges of a straight, unrotated image
/// land on whole pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum ImageEdgesArg {
    /// Each edge moves to the nearest pixel boundary, and an image thinner
    /// than a pixel fills one pixel.
    #[default]
    Snapped,
    /// Each edge is shaded by how much of the pixel the image covers.
    Antialiased,
}

/// `--fast-subpixel`, `--exact-glyphs`, `--text-stroke-width` and
/// `--image-edges`.
#[derive(clap::Args, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RasterFlags {
    /// Skip geometry smaller than half a device pixel, trading a
    /// little fidelity for speed at low zoom.
    ///
    /// OFF by default, because it is LOSSY: a form that small is not
    /// invisible, it contributes anti-aliased coverage, and a page
    /// carrying hundreds of them looks measurably lighter without
    /// them. pdfcer does not trade fidelity for speed on its own
    /// account -- the exact `/BBox` cull is always on
    /// and needs no flag; this is the inexact one, so it is yours to
    /// ask for.
    ///
    /// Worth it when a page holds a great deal of detail far below
    /// the resolution you are viewing it at -- a CAD sheet or a map at
    /// page-fit zoom. Measured on the gen-scale-demo banana, whole
    /// page: 1 468 ms -> 108 ms, with ZERO pixels different, because
    /// at that zoom the dropped objects are 1/70th of a pixel each.
    ///
    /// The loss shows up in between, not at the bottom: on the same
    /// page in a 1 pt window it changes 18 of 400 pixels at 20x and 82
    /// of 3 600 at 60x, by up to a quarter of a channel. Largest
    /// exactly where the speed-up is smallest.
    ///
    /// `subpixel_culled` on the result line reports how many objects
    /// were dropped, and is printed whether or not the flag is set --
    /// so a raster always carries the count of what it left out.
    #[arg(long)]
    pub(crate) fast_subpixel: bool,
    /// Fill every glyph from its outline at its exact position, instead
    /// of drawing repeated glyphs from a cached coverage mask.
    ///
    /// The default draws each distinct glyph once per size, angle and
    /// quarter-pixel position, then stamps it, which makes text-heavy
    /// pages markedly faster. The price is that a glyph may sit up to
    /// 1/8 pixel from its exact place and its edge pixels may differ by
    /// a few levels. Stroked, clipping and invisible text, pattern and
    /// soft-mask fills, and blend modes other than Normal are always
    /// drawn exactly.
    ///
    /// Use this when you compare rasters byte for byte, or measure
    /// against another renderer. `glyphs_from_mask_cache` on the result
    /// line counts the glyphs that were stamped (0 with this flag).
    #[arg(long)]
    pub(crate) exact_glyphs: bool,
    /// How an outline drawn round text (as Word does for bold made from
    /// a regular font) is shown when it is thinner than one pixel.
    /// `true-width` draws it as thin as the file says, so small bold text
    /// keeps its shape. `one-pixel-floor` draws it at least one pixel
    /// wide, which makes small bold text heavier and can fill in the gaps
    /// inside dense characters. A width of exactly 0 is one pixel either
    /// way, and lines that are not text always keep a one-pixel minimum.
    /// The file is not changed.
    #[arg(long, value_enum, default_value_t)]
    pub(crate) text_stroke_width: TextStrokeWidthArg,
    /// How the edges of an image that is not rotated or skewed are drawn,
    /// for colour images and for one-colour stencil images alike.
    /// `snapped` moves each edge to the nearest pixel boundary, so images
    /// placed edge to edge leave no faint seams, and an image thinner than
    /// a pixel still fills one pixel. `antialiased` shades each edge pixel
    /// by how much of it the image covers, so a stack of very thin images
    /// can look washed out. Rotated and skewed images are antialiased
    /// either way, and vector exports keep the exact position. The choice
    /// shows most under `--edge-antialiasing on`; the other modes already
    /// sample image edges hard. The file is not changed.
    #[arg(long, value_enum, default_value_t)]
    pub(crate) image_edges: ImageEdgesArg,
}

impl RasterFlags {
    /// Writes the choices into `options`. Field assignment, because
    /// `RenderOptions` is `#[non_exhaustive]`.
    pub(crate) fn apply(self, options: &mut pdfcer_render::RenderOptions) {
        options.subpixel_culling = self.fast_subpixel;
        options.text_stroke_width = match self.text_stroke_width {
            TextStrokeWidthArg::TrueWidth => pdfcer_render::TextStrokeWidth::TrueWidth,
            TextStrokeWidthArg::OnePixelFloor => pdfcer_render::TextStrokeWidth::OnePixelFloor,
        };
        options.image_edges = match self.image_edges {
            ImageEdgesArg::Snapped => pdfcer_render::ImageEdges::Snapped,
            ImageEdgesArg::Antialiased => pdfcer_render::ImageEdges::Antialiased,
        };
        if self.exact_glyphs {
            options.glyph_raster = pdfcer_render::GlyphRaster::Exact;
        }
    }
}
