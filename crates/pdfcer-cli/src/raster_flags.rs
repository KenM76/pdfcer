//! The rasteriser's speed-for-fidelity and thin-outline flags, shared by
//! `render-page` and `export-image`.
//!
//! The five raster choices (`--image-edges`, `--text-stroke-width`,
//! `--sub-pixel-fill`, `--glyph-raster`, `--unregistered-group`) are unset unless given: the saved
//! setting of the same name applies first (`crate::raster_choices`), then a
//! flag overrides it for this run.

/// `--text-stroke-width`: how an outline drawn round text that is thinner
/// than one pixel is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum TextStrokeWidthArg {
    /// The outline is drawn as thin as the file says, so a faint outline
    /// adds faint ink.
    TrueWidth,
    /// The outline is drawn at least one pixel wide, like a thin line.
    OnePixelFloor,
}

/// `--image-edges`: whether the edges of a straight, unrotated image
/// land on whole pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ImageEdgesArg {
    /// Each edge moves to the nearest pixel boundary, and an image thinner
    /// than a pixel fills one pixel.
    Snapped,
    /// Each edge is shaded by how much of the pixel the image covers.
    Antialiased,
}

/// `--glyph-raster`: how the shapes of characters are turned into pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum GlyphRasterArg {
    /// Each distinct character is drawn once and then stamped.
    Fast,
    /// Stamped as under fast, each character drawn by pdfcer's own
    /// exact-area rasteriser.
    Area,
    /// Every character is filled from its outline at its exact position.
    Exact,
}

/// `--unregistered-group`: whether content tagged with a layer the file
/// does not list is on a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum UnregisteredGroupArg {
    /// It is: it hides when that layer is off.
    Evaluate,
    /// It is not: it always shows.
    Ignore,
}

/// `--sub-pixel-fill`: how a filled shape smaller than one pixel is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SubPixelFillArg {
    /// Every pixel the shape touches is painted fully.
    Touched,
    /// Each pixel is shaded by how much of it the shape covers.
    Coverage,
}

/// `--fast-subpixel`, `--glyph-raster`, `--exact-glyphs`,
/// `--text-stroke-width`, `--image-edges`, `--sub-pixel-fill` and
/// `--unregistered-group`.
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
    ///
    /// The same as `--glyph-raster exact`.
    #[arg(long)]
    pub(crate) exact_glyphs: bool,
    /// How the shapes of characters are turned into pixels.
    ///
    /// `area` and `fast` both draw each distinct character
    /// once per size, angle and quarter-pixel position and then stamp it;
    /// they differ only in what draws that one copy. `fast` uses the
    /// general shape filler. `area` uses pdfcer's own rasteriser, which
    /// shades each edge pixel by exactly how much of it the character
    /// covers; edge pixels can differ from `fast` by a few levels, and
    /// nothing else changes. The two give the same pixels wherever
    /// characters are drawn hard-edged: under `--edge-antialiasing off`
    /// and `seamless`, and so under `auto`. `exact` stamps nothing and fills every
    /// character where it falls (see `--exact-glyphs`).
    ///
    /// `glyphs_from_mask_cache` on the result line counts the stamped
    /// characters under `fast` and `area`. The file is not changed.
    ///
    /// When the flag is not given, the saved `glyph_raster` setting
    /// applies (see `raster-choices`), else pdfcer's default, `area`.
    #[arg(long, value_enum, conflicts_with = "exact_glyphs")]
    pub(crate) glyph_raster: Option<GlyphRasterArg>,
    /// How an outline drawn round text (as Word does for bold made from
    /// a regular font) is shown when it is thinner than one pixel.
    /// `true-width` draws it as thin as the file says, so small bold text
    /// keeps its shape. `one-pixel-floor` draws it at least one pixel
    /// wide, which makes small bold text heavier and can fill in the gaps
    /// inside dense characters. A width of exactly 0 is one pixel either
    /// way, and lines that are not text always keep a one-pixel minimum.
    /// The file is not changed.
    ///
    /// When the flag is not given, the saved `text_stroke_width` setting
    /// applies (see `raster-choices`), else pdfcer's default, `true-width`.
    #[arg(long, value_enum)]
    pub(crate) text_stroke_width: Option<TextStrokeWidthArg>,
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
    ///
    /// When the flag is not given, the saved `image_edges` setting applies
    /// (see `raster-choices`), else pdfcer's default, `snapped`.
    #[arg(long, value_enum)]
    pub(crate) image_edges: Option<ImageEdgesArg>,
    /// How a filled shape smaller than one pixel in both directions is
    /// drawn. `touched` paints every pixel the shape touches fully, so no
    /// shape disappears however small it is. `coverage` shades each pixel
    /// by how much of it the shape covers, as a larger shape is drawn, so
    /// a lone dot can nearly vanish and a field of tiny dots looks
    /// lighter. Lines, text, images and vector exports are not affected.
    /// The file is not changed.
    ///
    /// When the flag is not given, the saved `sub_pixel_fill` setting
    /// applies (see `raster-choices`), else pdfcer's default, `touched`.
    #[arg(long, value_enum)]
    pub(crate) sub_pixel_fill: Option<SubPixelFillArg>,
    /// Whether page content marked as belonging to a layer that the file's
    /// list of layers does not name is treated as on a layer. `evaluate`
    /// (PDF 1.7) hides it when that layer is off; `ignore` (PDF 2.0) always
    /// shows it. Content on a listed layer, a visibility expression, and an
    /// annotation, image or form with its own layer are the same either
    /// way. The file is not changed.
    ///
    /// When the flag is not given, the saved `unregistered_group` setting
    /// applies (see `raster-choices`), else pdfcer's default, `evaluate`.
    #[arg(long, value_enum)]
    pub(crate) unregistered_group: Option<UnregisteredGroupArg>,
}

impl RasterFlags {
    /// Writes the flags that were given into `options`, over whatever the
    /// saved settings put there. Field assignment, because `RenderOptions`
    /// is `#[non_exhaustive]`.
    pub(crate) fn apply(self, options: &mut pdfcer_render::RenderOptions) {
        options.subpixel_culling = self.fast_subpixel;
        if let Some(width) = self.text_stroke_width {
            options.text_stroke_width = match width {
                TextStrokeWidthArg::TrueWidth => pdfcer_render::TextStrokeWidth::TrueWidth,
                TextStrokeWidthArg::OnePixelFloor => pdfcer_render::TextStrokeWidth::OnePixelFloor,
            };
        }
        if let Some(edges) = self.image_edges {
            options.image_edges = match edges {
                ImageEdgesArg::Snapped => pdfcer_render::ImageEdges::Snapped,
                ImageEdgesArg::Antialiased => pdfcer_render::ImageEdges::Antialiased,
            };
        }
        if let Some(fill) = self.sub_pixel_fill {
            options.sub_pixel_fill = match fill {
                SubPixelFillArg::Touched => pdfcer_render::SubPixelFill::Touched,
                SubPixelFillArg::Coverage => pdfcer_render::SubPixelFill::Coverage,
            };
        }
        match self.glyph_raster {
            _ if self.exact_glyphs => options.glyph_raster = pdfcer_render::GlyphRaster::Exact,
            Some(GlyphRasterArg::Fast) => options.glyph_raster = pdfcer_render::GlyphRaster::Fast,
            Some(GlyphRasterArg::Area) => options.glyph_raster = pdfcer_render::GlyphRaster::Area,
            Some(GlyphRasterArg::Exact) => options.glyph_raster = pdfcer_render::GlyphRaster::Exact,
            None => {}
        }
        if let Some(mode) = self.unregistered_group {
            options.unregistered_group = match mode {
                UnregisteredGroupArg::Evaluate => pdfcer_render::UnregisteredGroup::Evaluate,
                UnregisteredGroupArg::Ignore => pdfcer_render::UnregisteredGroup::Ignore,
            };
        }
    }

    /// Whether a flag given for this run decides the raster choice `key`.
    pub(crate) fn overrides(self, key: &str) -> bool {
        match key {
            "image_edges" => self.image_edges.is_some(),
            "text_stroke_width" => self.text_stroke_width.is_some(),
            "sub_pixel_fill" => self.sub_pixel_fill.is_some(),
            "glyph_raster" => self.exact_glyphs || self.glyph_raster.is_some(),
            "unregistered_group" => self.unregistered_group.is_some(),
            _ => false,
        }
    }
}
