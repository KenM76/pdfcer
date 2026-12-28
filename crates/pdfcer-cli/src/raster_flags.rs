//! The rasteriser's speed-for-fidelity flags, shared by `render-page` and
//! `export-image`.

/// `--fast-subpixel` and `--exact-glyphs`.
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
}

impl RasterFlags {
    /// Writes both choices into `options`. Field assignment, because
    /// `RenderOptions` is `#[non_exhaustive]`.
    pub(crate) fn apply(self, options: &mut pdfcer_render::RenderOptions) {
        options.subpixel_culling = self.fast_subpixel;
        if self.exact_glyphs {
            options.glyph_raster = pdfcer_render::GlyphRaster::Exact;
        }
    }
}
